use std::{io::Cursor, path::PathBuf};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    App,
    auth::{Input, Member},
    error::{Error, Result},
};

/// The website shrinks photos before sending them, so these limits are only met when a browser can't do that.
pub const MAX_UPLOAD: usize = 10 * 1024 * 1024;
const MAX_PHOTOS: i64 = 6;
/// A picture takes 3 bytes of memory per pixel while we work on it, however small its file is.
const MAX_PIXELS: u64 = 25_000_000;

#[derive(Serialize)]
pub struct Added {
    id: Uuid,
}

/// Takes the file itself as the request body.
pub async fn add(
    State(app): State<App>,
    Member(me): Member,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Added>)> {
    // Like JSON, an image content type is something other websites can't send here from a visitor's browser.
    let is_image = headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|t| t.as_bytes().starts_with(b"image/"));
    if !is_image {
        return Err(Error::invalid("That file isn't a photo."));
    }
    app.limits.check(
        format!("photo {me}"),
        40,
        std::time::Duration::from_secs(3600),
    )?;
    let count = "select count(*) from photos where user_id = $1";
    let full = || Error::invalid("You can have up to 6 photos. Remove one first.");
    if sqlx::query_scalar::<_, i64>(count)
        .bind(me)
        .fetch_one(&app.db)
        .await?
        >= MAX_PHOTOS
    {
        return Err(full());
    }

    let turn = app.resizing.acquire().await?;
    let (large, small) = tokio::task::spawn_blocking(move || prepare(&body)).await??;
    drop(turn);

    let id = Uuid::new_v4();
    let [large_path, small_path] = files(&app, id);
    tokio::fs::write(&large_path, large).await?;
    tokio::fs::write(&small_path, small).await?;

    let mut tx = app.db.begin().await?;
    // Holding the profile row makes uploads from the same person wait for each other, so the count is right.
    sqlx::query("select 1 from profiles where user_id = $1 for update")
        .bind(me)
        .execute(&mut *tx)
        .await?;
    if sqlx::query_scalar::<_, i64>(count)
        .bind(me)
        .fetch_one(&mut *tx)
        .await?
        >= MAX_PHOTOS
    {
        sqlx::query("insert into photo_trash (id) values ($1)")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(full());
    }
    sqlx::query(
        "insert into photos (id, user_id, position)
         select $1, $2, coalesce(max(position), 0) + 1 from photos where user_id = $2",
    )
    .bind(id)
    .bind(me)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Added { id })))
}

/// Takes all the photo ids in their new order. The first one is the main photo.
pub async fn reorder(
    State(app): State<App>,
    Member(me): Member,
    Input(ids): Input<Vec<Uuid>>,
) -> Result<StatusCode> {
    sqlx::query(
        "update photos set position = o.position
         from unnest($2::uuid[]) with ordinality as o (id, position)
         where photos.id = o.id and photos.user_id = $1",
    )
    .bind(me)
    .bind(
        ids.into_iter()
            .take(MAX_PHOTOS as usize)
            .collect::<Vec<_>>(),
    )
    .execute(&app.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove(
    State(app): State<App>,
    Member(me): Member,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    let gone = sqlx::query("delete from photos where id = $1 and user_id = $2")
        .bind(id)
        .bind(me)
        .execute(&app.db)
        .await?
        .rows_affected();
    if gone == 0 {
        return Err(Error::NotFound);
    }
    empty_trash(&app).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the files of photos that are gone from the database.
pub async fn empty_trash(app: &App) -> anyhow::Result<()> {
    loop {
        let mut tx = app.db.begin().await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "select id from photo_trash order by deleted_at limit 100 for update skip locked",
        )
        .fetch_all(&mut *tx)
        .await?;
        if ids.is_empty() {
            return Ok(());
        }
        for id in &ids {
            for path in files(app, *id) {
                match tokio::fs::remove_file(&path).await {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
            }
        }
        sqlx::query("delete from photo_trash where id = any($1)")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
}

/// The same photo under another id, without using more space. Each can be deleted on its own.
pub async fn link(app: &App, photo: Uuid, copy: Uuid) -> anyhow::Result<()> {
    for (from, to) in files(app, photo).iter().zip(files(app, copy)) {
        tokio::fs::hard_link(from, to).await?;
    }
    Ok(())
}

fn files(app: &App, id: Uuid) -> [PathBuf; 2] {
    let dir = &app.config.photo_dir;
    [
        dir.join(format!("{id}.jpg")),
        dir.join(format!("{id}-small.jpg")),
    ]
}

/// Makes the two JPEGs we keep from whatever was uploaded. Only the pixels and color profile carry over: the date,
/// the camera and the place the photo was taken are left behind.
fn prepare(upload: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let unreadable = |_| Error::invalid("We can't read that photo. Try a JPEG, PNG or WebP file.");
    let mut decoder = ImageReader::new(Cursor::new(upload))
        .with_guessed_format()
        .map_err(anyhow::Error::from)?
        .into_decoder()
        .map_err(unreadable)?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Error::invalid(
            "That photo is too large. Try a smaller copy of it.",
        ));
    }
    if w.min(h) < 200 {
        return Err(Error::invalid(
            "That photo is too small. Try one at least 200 pixels wide and tall.",
        ));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    decoder.set_limits(limits).map_err(unreadable)?;
    let orientation = decoder.orientation().map_err(unreadable)?;
    // Phones shoot in wider color than the web's default, and without this note the colors come out dull.
    let icc = decoder
        .icc_profile()
        .ok()
        .flatten()
        .filter(|p| p.len() <= 4096);

    let picture = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    let mut large = shrink(picture, 1600);
    large.apply_orientation(orientation);
    let large = on_white(large);
    let small = shrink(DynamicImage::ImageRgb8(large.clone()), 640).into_rgb8();
    Ok((jpeg(&large, 82, &icc)?, jpeg(&small, 78, &icc)?))
}

fn shrink(picture: DynamicImage, side: u32) -> DynamicImage {
    if picture.width().max(picture.height()) <= side {
        return picture;
    }
    // The good filter needs a lot of memory for a big picture, so a simple one brings it down to twice the final size first.
    let picture = if picture.width().max(picture.height()) > side * 2 {
        picture.thumbnail(side * 2, side * 2)
    } else {
        picture
    };
    picture.resize(side, side, FilterType::CatmullRom)
}

/// JPEG has no transparency, so see-through parts become white instead of black.
fn on_white(picture: DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.into_rgb8();
    }
    let rgba = picture.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0.map(u32::from);
        Rgb([r, g, b].map(|c| ((c * a + 255 * (255 - a)) / 255) as u8))
    })
}

fn jpeg(picture: &RgbImage, quality: u8, icc: &Option<Vec<u8>>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    if let Some(icc) = icc {
        encoder
            .set_icc_profile(icc.clone())
            .map_err(anyhow::Error::from)?;
    }
    encoder.encode_image(picture)?;
    Ok(out)
}
