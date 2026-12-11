-- Where the city is, from api/src/places.tsv. Never anyone's own location.
alter table profiles add lat double precision, add lon double precision, add check ((lat is null) = (lon is null));

-- As the crow flies. Null if either place is unknown.
create function miles_between(lat1 double precision, lon1 double precision, lat2 double precision, lon2 double precision)
returns double precision language sql immutable parallel safe as $$
    select 7918 * asin(sqrt(
        sin(radians(lat2 - lat1) / 2) ^ 2 + cos(radians(lat1)) * cos(radians(lat2)) * sin(radians(lon2 - lon1) / 2) ^ 2))
$$;

-- So "pokemon" finds "Pokémon".
create extension if not exists unaccent;
