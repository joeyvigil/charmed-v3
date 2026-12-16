#!/usr/bin/env python3
"""Fills the development database with the made-up people from the mock-ups. Safe to run again.

    docker compose up -d db && (cd api && cargo run)   # the API creates the tables
    dev/seed.py

Nobody can log in as them: they have no password. Never run this on the real site.

    dev/seed.py --demo FOLDER

makes demo.sql and photos/ for the demo's own database instead (see deploy/README.md), with the member that visitors
get a copy of (api/src/demo.rs) and their conversations.
"""
import json
import pathlib, shutil, subprocess, sys, uuid

P = [
 ("rosa", "Rosa", 30, "Woman", "Chicago, IL", ["Dating"], ["Switch", "Tabletop"], "Rosé Pine Dawn", "Pastry chef, so my evenings start at 3 p.m. I play Overcooked to relax, which tells you a lot. I'll bring dessert if you bring a board game.", "Want someday", "Open to kids", "Sometimes", ["Baking", "Live music"], ["Mario Kart", "Overcooked", "Catan"], ["Ratatouille", "Paddington 2", "Chef"], ["The Bear", "Fleabag"], ["Kitchen Confidential", "Circe", "Beach Read"]),
 ("marcus", "Marcus", 33, "Man", "Evanston, IL", ["Dating", "Friends"], ["PC", "Tabletop"], "Kanagawa", "I've run the same D&D campaign for six years and the party still hasn't found the actual villain. Librarian by day.", "Cat", "Not sure", "Never", ["Reading", "Painting minis", "Coffee"], ["D&D", "Baldur's Gate 3", "Hades"], ["The Princess Bride", "Dune", "Arrival"], ["Severance", "Twin Peaks"], ["The Hobbit", "Piranesi", "Mort"]),
 ("maya", "Maya", 29, "Woman", "Milwaukee, WI", ["Dating", "Someone to play with"], ["PC", "Switch", "Tabletop"], "Everforest", "Nurse, plant person, and owner of a cat who thinks the keyboard is a bed. I want someone to share a farm with: in Stardew first, then we'll see. I will trade you sheep for brick.", "Cat", "Want kids", "Sometimes", ["Houseplants", "Hiking", "Thrifting", "Baking"], ["Stardew Valley", "Catan", "Hades", "Overcooked", "Mario Kart"], ["Spirited Away", "Arrival", "Moonstruck"], ["Derry Girls", "Fleabag", "The Good Place"], ["Circe", "Project Hail Mary", "Braiding Sweetgrass"]),
 ("theo", "Theo", 34, "Man", "Indianapolis, IN", ["Friends", "Someone to play with"], ["PlayStation", "PC"], "Nord", "New dad energy without the kid: in bed by midnight, very into soup. Looking for a calm Apex squad that laughs when we lose.", "Dog", "Open to kids", "Sober", ["Cooking"], ["Apex Legends", "Hades"], ["Heat", "Paddington 2", "The Thing"], ["The Wire", "Ted Lasso"], ["Dune", "Salt Fat Acid Heat"]),
 ("priya", "Priya", 26, "Woman", "Columbus, OH", ["Dating"], ["PC"], "Gruvbox", "Grad student on my third Baldur's Gate playthrough and my first thesis draft. Guess which is going better.", "No pets", "Not sure", "Sometimes", ["Reading", "Karaoke"], ["Baldur's Gate 3", "Stardew Valley", "D&D"], ["Arrival", "Parasite", "Clueless"], ["Succession", "Arcane", "Derry Girls"], ["Babel", "Piranesi", "The Secret History"]),
 ("devon", "Devon", 31, "Man", "Atlanta, GA", ["Someone to play with", "Dating"], ["Xbox", "PC"], "Retro 82", "Sound engineer, so yes, my mic is good. I call out everything and I never rage quit.", "Dog", "Want kids", "Sometimes", ["Making music", "Live music", "Cooking"], ["Apex Legends", "Mario Kart", "Hades"], ["Whiplash", "Mad Max: Fury Road"], ["Atlanta", "Arcane"], ["Dilla Time"]),
 ("kai", "Kai", 28, "Nonbinary", "Denver, CO", ["Friends", "Dating"], ["Switch", "PC"], "Catppuccin Latte", "I draw comics and grow pumpkins, both on screen and off. Best friend material, possibly more.", "Other pets", "Don't want kids", "Never", ["Drawing", "Gardening", "Cosplay"], ["Stardew Valley", "Overcooked", "Mario Kart"], ["Howl's Moving Castle", "Nope", "Coraline"], ["Adventure Time", "Arcane"], ["Nimona", "The Hobbit"]),
 ("june", "June", 25, "Woman", "Seattle, WA", ["Friends", "Someone to play with"], ["PC", "Tabletop"], "Tokyo Night", "I collect board games faster than I can find people to play them with. Help me with this problem.", "Cat", "Open to kids", "Never", ["Photography", "Hiking"], ["Catan", "Stardew Valley", "Baldur's Gate 3"], ["Knives Out", "Clue", "Spirited Away"], ["Survivor", "The Good Place"], ["Project Hail Mary", "Emma", "The Westing Game"]),
]

# The demo's member, in the same order as above.
ALEX = ("alex", "Alex", 28, "Nonbinary", "Chicago, IL", ["Dating", "Friends", "Someone to play with"], ["PC", "Switch", "Tabletop"], "Catppuccin", "I fix bikes for a living and lose at Catan for fun. Looking for a regular co-op partner, and if we end up cooking dinner together too, even better.", "Cat", "Open to kids", "Sometimes", ["Hiking", "Cooking", "Live music"], ["Hades", "Catan", "Stardew Valley", "Overcooked", "D&D"], ["Spirited Away", "Knives Out", "Arrival"], ["The Bear", "Derry Girls", "Severance"], ["Circe", "The Hobbit", "Project Hail Mary"])
# No names of days: the times move along. Who, then each message: minutes ago, who wrote it, and what. The newest one is unread when it's theirs, and a
# conversation Alex never wrote in is a request.
TALKS = [
 ("maya", [
  (2905, "maya", "Okay, important question. Do you put the chickens or the cows first?"),
  (2890, "alex", "Chickens. They're basically a starter pet. Cows are a commitment."),
  (2884, "maya", "Correct answer. You may visit the farm."),
  (1480, "alex", "I have a spare evening tomorrow and a suspicious number of parsnips"),
  (1466, "maya", "Tomorrow works! I'm off at 7"),
  (34, "maya", "My cat just sat on the keyboard and sold my best sheep"),
  (33, "maya", "Anyway, still on for tonight? I'll start the server"),
 ]),
 ("rosa", [
  (4400, "alex", "Is it weird that Overcooked stresses me out more than actual cooking?"),
  (4320, "rosa", "Not weird at all. My real kitchen has fewer moving floors"),
  (4312, "rosa", "Usually"),
  (4300, "alex", "There's a board game night at the cafe on Clark this week. I could lose to you at Catan?"),
  (3010, "rosa", "I'd love that. I'll bring lemon tarts, you bring sheep"),
  (130, "rosa", "Tarts are in the oven. Is 6 still good?"),
 ]),
 ("marcus", [
  (8700, "marcus", "I need a fifth for my D&D table. How do you feel about a bard with a secret?"),
  (8640, "alex", "I feel great about a bard with a secret. What's the secret?"),
  (8630, "marcus", "He can't sing."),
  (8600, "alex", "I'm in. Building him tonight."),
  (1600, "marcus", "Session is this weekend. The party has already stolen a boat"),
  (1570, "alex", "Perfect. I'll bring snacks and a sea shanty he'll ruin"),
 ]),
 ("theo", [
  (11500, "theo", "Looking for one more on calm Apex nights. No yelling, some soup talk"),
  (11420, "alex", "I'm terrible, but I'm very polite about it"),
  (11400, "theo", "That's the whole job description"),
  (5800, "alex", "Good games last night! Also I made the lentil one. Life changing."),
 ]),
 ("june", [
  (300, "alex", "Your board game shelf is incredible. What's the one nobody ever agrees to play with you?"),
 ]),
 ("kai", [
  (95, "kai", "Hi! Fellow Stardew person. I'm drawing a comic about the mines and need someone to tell me if the slime jokes land"),
 ]),
 ("devon", [
  (1290, "devon", "Saw Hades on your shelf. What's your go-to weapon? There's only one wrong answer"),
 ]),
]

# Who does sports. Everyone else has an empty spot there.
SPORTS = {"alex": ["Cycling", "Climbing"], "rosa": ["Volleyball"], "maya": ["Pickleball"], "theo": ["Running", "Soccer"], "priya": ["Climbing"], "devon": ["Basketball"], "june": ["Cycling"]}

def q(s): return "'" + s.replace("'", "''") + "'"
def arr(xs): return "array[" + ",".join(map(q, xs)) + "]::text[]"

DEMO = pathlib.Path(sys.argv[2]) if sys.argv[1:2] == ["--demo"] else None
ROOT = pathlib.Path(__file__).resolve().parent.parent
copies = []
places = dict((l[0], l[1:]) for l in (x.split("\t") for x in (ROOT / "api/src/places.tsv").read_text().splitlines()))
database = "charmed_demo" if DEMO else "charmed_dev"
sql = [f"do $$ begin if current_database() <> '{database}' then raise exception 'not {database}'; end if; end $$;",
       "begin;", "delete from users where email like '%@sample.invalid';"]
if DEMO:
    P.append(ALEX)
    sql.append("delete from users where email = 'demo@charmed.lol' or email like '%@demo.invalid';")
def address(key): return q("demo@charmed.lol" if key == "alex" else key + "@sample.invalid")
def member(key): return f"(select id from users where email = {address(key)})"
for (key, name, age, gender, city, goals, platforms, theme, bio, pets, kids, drinking, hobbies, *shelf) in P:
    mail = address(key)
    sql.append(f"insert into users (email, password_hash, email_verified_at) values ({mail}, 'none', now());")
    sql.append("insert into profiles (user_id, name, birthdate, gender, city, lat, lon, looking_for, platforms, theme, bio, pets, kids, drinking) "
               f"select id, {q(name)}, current_date - interval '{age} years 100 days', {q(gender)}, {q(city)}, {', '.join(places[city])}, {arr(goals)}, {arr(platforms)}, {q(theme)}, {q(bio)}, {q(pets)}, {q(kids)}, {q(drinking)} from users where email = {mail};")
    shelf_json = json.dumps(dict(zip(["games", "movies", "shows", "books", "hobbies", "sports"], [*shelf, hobbies, SPORTS.get(key, [])])))
    sql.append(f"update profiles set shelf = {q(shelf_json)} where user_id = (select id from users where email = {mail});")
    for i, f in enumerate([f"{key}.jpg"] + sorted(x.name for x in (ROOT / "dev/photos").glob(f"{key}-*.jpg")), 1):
        photo = uuid.uuid4()
        for size in ("", "-small"):
            copies.append((ROOT / "dev/photos" / f, (DEMO / "photos" if DEMO else ROOT / "data/photos") / f"{photo}{size}.jpg"))
        sql.append(f"insert into photos (id, user_id, position) select '{photo}', id, {i} from users where email = {mail};")
for key, said in TALKS if DEMO else []:
    talk, me, them = uuid.uuid4(), member("alex"), member(key)
    replied = next((ago for ago, who, _ in said if who != said[0][1]), None)
    at = lambda ago: f"now() - interval '{ago} minutes'"
    sql.append("insert into conversations (id, a, b, started_by, created_at, last_at, replied_at) values "
               f"('{talk}', least({me}, {them}), greatest({me}, {them}), {member(said[0][1])}, {at(said[0][0])}, {at(said[-1][0])}, {at(replied) if replied else 'null'});")
    for ago, who, body in said:
        sql.append(f"insert into messages (conversation, sender, body, created_at) values ('{talk}', {member(who)}, {q(body)}, {at(ago)});")
# What search looks for words and games in, as the API keeps them when a profile is saved.
sql.append("update profiles set words = profile_words(user_id), games = profile_games(user_id);")
sql.append("commit;")
if DEMO:
    (DEMO / "photos").mkdir(parents=True, exist_ok=True)
    for a, b in copies:
        shutil.copy(a, b)
    (DEMO / "demo.sql").write_text("\n".join(sql) + "\n")
    sys.exit(print(f"Made {DEMO}/demo.sql and {len(copies)} photo files."))
run = subprocess.run(["docker", "compose", "exec", "-T", "db", "psql", "-q", "-v", "ON_ERROR_STOP=1", "-U", "charmed", "charmed_dev"],
                     input="\n".join(sql), text=True, cwd=ROOT)
if run.returncode == 0:
    for a, b in copies:
        shutil.copy(a, b)
print(f"Added {len(P)} sample people." if run.returncode == 0 else "Nothing was added.")
sys.exit(run.returncode)
