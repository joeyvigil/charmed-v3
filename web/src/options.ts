import type { Kind } from "./api";

// The API checks against the same lists in api/src/people.rs.
export const GENDERS = ["Woman", "Man", "Nonbinary"];
export const GENDER_NAMES: Record<string, string> = { Woman: "Women", Man: "Men", Nonbinary: "Nonbinary people" };
export const GOALS = ["Dating", "Friends", "Someone to play with"];
export const PLATFORMS = ["PC", "Switch", "PlayStation", "Xbox", "Mobile", "Tabletop"];
export const PETS = ["Dog", "Cat", "Dog and cat", "Other pets", "No pets", "Want someday"];
export const KIDS = ["Have kids", "Want kids", "Don't want kids", "Open to kids", "Not sure"];
export const DRINKING = ["Never", "Sometimes", "Often", "Sober"];

export const MAX_PHOTOS = 6;
export const MAX_HOBBIES = 10;
export const SHELF_LIMIT: Record<Kind, number> = { games: 5, movies: 3, shows: 3, books: 3 };

// Only suggestions: people can type in anything.
export const HOBBIES = [
  "Hiking", "Cooking", "Baking", "Reading", "Live music", "Making music", "Drawing", "Photography", "Gardening",
  "Climbing", "Cosplay", "Movies", "Travel", "Fitness",
];
export const TITLES: Record<Kind, string[]> = {
  games: [
    // The first ones show before anyone types, so they're a bit of everything.
    "Stardew Valley", "Catan", "Basketball", "Mario Kart", "D&D", "Pickleball", "Hades", "Chess", "Baldur's Gate 3", "Overcooked",
    "Apex Legends", "Animal Crossing", "Balatro", "Bowling", "Celeste", "Darts", "Disc golf", "Elden Ring", "Final Fantasy XIV",
    "Football", "Fortnite", "Golf", "It Takes Two", "League of Legends", "Minecraft", "Poker", "Pool", "Rocket League", "Soccer",
    "Softball", "Tennis", "The Sims 4", "Ticket to Ride", "Trivia", "Valorant", "Volleyball", "Wingspan", "Zelda",
  ],
  movies: [
    "Spirited Away", "Arrival", "Knives Out", "Dune", "Parasite", "The Princess Bride", "Paddington 2", "Ratatouille", "Clueless",
    "The Thing", "Coraline", "Whiplash",
  ],
  shows: [
    "Severance", "Derry Girls", "Andor", "Arcane", "The Bear", "Fleabag", "The Good Place", "Ted Lasso", "Adventure Time",
    "Twin Peaks", "Succession", "Survivor",
  ],
  books: [
    "Project Hail Mary", "Piranesi", "Dune", "The Hobbit", "Circe", "Babel", "Emma", "The Secret History", "Beach Read", "Nimona",
    "Mort", "Kitchen Confidential",
  ],
};
