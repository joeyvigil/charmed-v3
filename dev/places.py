#!/usr/bin/env python3
"""Makes api/src/places.tsv, the list of US places people pick their city from, out of public Census files.

    dev/places.py      # about once a year is plenty

One place per line, most people first: name, latitude, longitude.
"""
import csv, io, math, pathlib, re, urllib.request, zipfile

GEO = "https://www2.census.gov/geo/docs/maps-data/data/gazetteer/"
PEOPLE = "https://www2.census.gov/programs-surveys/popest/datasets/2020-2025/cities/totals/sub-est2025.csv"

def fetch(url):
    with urllib.request.urlopen(url, timeout=120) as r:
        return r.read()

def table(path, sep, encoding):
    z = zipfile.ZipFile(io.BytesIO(fetch(GEO + path)))
    rows = [[c.strip() for c in l.split(sep)] for l in z.read(z.namelist()[0]).decode(encoding).splitlines()]
    return [dict(zip(rows[0], r)) for r in rows[1:]]

# What the Census calls them, and what people do.
RENAME = {
    "Urban Honolulu": "Honolulu", "Boise City": "Boise", "San Buenaventura (Ventura)": "Ventura",
    "El Paso de Robles (Paso Robles)": "Paso Robles", "Nashville-Davidson": "Nashville", "Louisville/Jefferson County": "Louisville",
    "Lexington-Fayette": "Lexington", "Athens-Clarke County": "Athens", "Augusta-Richmond County": "Augusta",
    "Macon-Bibb County": "Macon", "Anaconda-Deer Lodge County": "Anaconda", "Butte-Silver Bow": "Butte",
}
KINDS = (r" (city and borough|consolidated government|metropolitan government|metro government|unified government|urban county|"
         r"city|town|village|borough|charter township|township|municipality|plantation|corporation|CDP|comunidad|zona urbana)$")

def name_of(row):
    name = re.sub(r" \(balance\)$", "", row["NAME"])
    name = re.sub(KINDS, "", name)
    return RENAME.get(name, name)

def miles(a, b):
    la, lb = math.radians(a["lat"]), math.radians(b["lat"])
    h = math.sin((la - lb) / 2) ** 2 + math.cos(la) * math.cos(lb) * math.sin(math.radians(a["lon"] - b["lon"]) / 2) ** 2
    return 7918 * math.asin(math.sqrt(h))

people, counties = {}, {}
for r in csv.DictReader(io.StringIO(fetch(PEOPLE).decode("latin-1"))):
    n = int(r["POPESTIMATE2025"])
    if r["SUMLEV"] == "162": people[r["STATE"] + r["PLACE"]] = n
    if r["SUMLEV"] == "061": people[r["STATE"] + r["COUNTY"] + r["COUSUB"]] = n
    if r["SUMLEV"] == "050":
        counties[r["STATE"] + r["COUNTY"]] = r["NAME"]
        people[r["STATE"] + r["COUNTY"]] = n
# Places without a local government are only counted every ten years.
for r in table("Gaz_places_national.zip", "\t", "latin-1"):
    people.setdefault(r["GEOID"], int(r["POP10"]))

rows = table("2025_Gazetteer/2025_Gaz_place_national.zip", "|", "utf-8")
# In these states many people live in a town or township that isn't in the list of places.
for r in table("2025_Gazetteer/2025_Gaz_cousubs_national.zip", "|", "utf-8"):
    borough = r["FUNCSTAT"] == "G" and r["USPS"] == "NY"
    if borough or r["FUNCSTAT"] == "A" and r["USPS"] in "CT MA ME MI NH NJ NY PA RI VT".split():
        rows.append(r)

found = []
for r in rows:
    geo = r["GEOID"]
    borough = r["FUNCSTAT"] == "G" and len(geo) == 10
    found.append({"name": name_of(r), "state": r["USPS"], "county": counties.get(geo[:5]) if len(geo) == 10 else None,
                  "people": people.get(geo[:5] if borough else geo, 0), "lat": float(r["INTPTLAT"]), "lon": float(r["INTPTLONG"])})
found.sort(key=lambda p: (-p["people"], p["state"], p["name"]))

# Two places can share a name. Nearby ones are usually a village inside a town, and count as one.
kept = {}
for p in found:
    label = f"{p['name']}, {p['state']}"
    twin = kept.get(label.lower())
    if twin and (miles(p, twin) < 20 or not p["county"]):
        continue
    if twin:
        label = f"{p['name']} ({p['county']}), {p['state']}"
    kept.setdefault(label.lower(), {**p, "label": label})

out = pathlib.Path(__file__).resolve().parent.parent / "api/src/places.tsv"
out.write_text("".join(f"{p['label']}\t{p['lat']:.3f}\t{p['lon']:.3f}\n" for p in kept.values()), encoding="utf-8")
print(f"{len(kept)} places, {out.stat().st_size // 1024} KB")
