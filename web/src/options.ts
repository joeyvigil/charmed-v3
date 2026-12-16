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
/** On the shelf: this many of each kind, and of all kinds together. */
export const OF_A_KIND = 5;
export const ON_SHELF = 20;

// Only suggestions: people can type in anything. The first eight show before they do.
export const TITLES: Record<Kind, string[]> = {
  games: [
    "Stardew Valley", "Hades", "Catan", "Baldur's Gate 3", "Mario Kart", "Chess", "Overcooked", "D&D", "Apex Legends",
    "Animal Crossing", "Balatro", "Bowling", "Celeste", "Darts", "Elden Ring", "Final Fantasy XIV", "Fortnite", "It Takes Two",
    "League of Legends", "Minecraft", "Poker", "Pool", "Rocket League", "The Sims 4", "Ticket to Ride", "Trivia", "Valorant",
    "Wingspan", "Zelda",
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
  hobbies: [
    "Hiking", "Cooking", "Live music", "Baking", "Photography", "Gardening", "Drawing", "Travel", "Camping", "Coffee", "Cosplay",
    "Crafts", "Dancing", "Karaoke", "Making music", "Painting minis", "Thrifting", "Volunteering", "Writing",
  ],
  sports: [
    "Basketball", "Soccer", "Running", "Pickleball", "Climbing", "Tennis", "Football", "Cycling", "Baseball", "Disc golf",
    "Golf", "Hockey", "Martial arts", "Skating", "Skiing", "Softball", "Surfing", "Swimming", "Volleyball", "Yoga",
  ],
};
