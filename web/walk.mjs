// Walks through the running site in a real browser, the way a new member would, and fails on any crash, error in the
// browser or page that is wider than the screen. Needs `docker compose --profile app up -d --build` and Chromium.
// Set SHOTS to a folder to also save screenshots.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

const SITE = process.env.SITE ?? "http://localhost:8100";
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const docker = (...args) => execFileSync("docker", ["compose", "--profile", "app", ...args], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
const email = `walk-${Date.now()}@example.com`;
const problems = [];

const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/usr/bin/chromium", args: ["--no-sandbox"] });
const page = await browser.newPage();
page.setDefaultTimeout(15_000);
page.on("pageerror", (e) => problems.push(`crash: ${e}`));
// The browser also logs every refused request, such as a wrong password. Those are expected.
page.on("console", (m) => m.type() === "error" && !m.text().startsWith("Failed to load resource") && problems.push(m.text()));
page.on("response", (r) => r.status() >= 500 && problems.push(`${r.status()} ${r.url()}`));
let confirmLeaving = true;
const dialogs = [];
page.on("dialog", (d) => {
  dialogs.push(d.message());
  return confirmLeaving ? d.accept() : d.dismiss();
});

const button = (text) => page.locator(`::-p-xpath(//*[self::button or self::a][normalize-space()="${text}"])`);
const see = (text) => page.waitForFunction((t) => document.body.innerText.includes(t), {}, text);
async function fill(label, value) {
  await page.locator(`::-p-aria(${label})`).fill(value);
}
async function look(name) {
  for (const [size, width, height] of [["wide", 1280, 800], ["phone", 390, 844]]) {
    await page.setViewport({ width, height });
    await page.evaluate(() => new Promise((r) => setTimeout(r, 250)));
    const extra = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    if (extra > 0) problems.push(`${name} is ${extra}px too wide on a ${size} screen`);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}-${size}.png`, fullPage: true });
  }
  await page.setViewport({ width: 1280, height: 800 });
}
async function step(name, action) {
  process.stdout.write(`${name}… `);
  await action();
  console.log("ok");
}

try {
  await step("sign up", async () => {
    await page.goto(SITE);
    await fill("First name", "Walker");
    await look("signup");
    await fill("Email", email);
    await fill("Password (8 characters or more)", "correct horse");
    await fill("Birthday", "1998-04-12");
    await button("Create account").click();
    await see("Check your email");
  });
  await step("confirm the email", async () => {
    const link = docker("logs", "--tail", "60", "app").match(/http\S+\/verify#\w+/g).at(-1);
    await page.goto(link);
    await see("let's set up your profile");
  });
  await step("add photos", async () => {
    const files = ["alex.jpg", "alex-hike.jpg"].map((f) => `${ROOT}dev/photos/${f}`);
    await (await page.waitForSelector(".slot input")).uploadFile(...files);
    await page.waitForFunction(() => document.querySelectorAll(".photos img").length === 2 && !document.querySelector("[aria-busy=true]"));
    const first = () => page.$eval(".photos img", (i) => i.src);
    const before = await first();
    await page.locator("::-p-aria(Make photo 2 your main photo)").click();
    await page.waitForFunction((src) => document.querySelector(".photos img").src !== src, {}, before);
  });
  await step("the required parts are asked for", async () => {
    await button("Save and see people").click();
    await see("Add your city");
    await fill("City", "Nowhereville");
    await button("Dating").click();
    await button("Save and see people").click();
    await see("don't know that city");
    await button("Dating").click();
  });
  await step("fill in the profile", async () => {
    await fill("City", "chica");
    await button("Chicago, IL").click();
    await button("Women").click();
    await page.locator("textarea").fill("Map maker at work, map completionist at home.");
    await button("Dating").click();
    for (const game of ["Hades", "Catan"]) await button(game).click();
    await fill("Find a game to add", "My Own Game");
    await button("Add “My Own Game”").click();
    await button("Books").click();
    await button("Piranesi").click();
    await button("Hiking").click();
    await button("Nord").click();
    await look("edit");
    await button("Preview").click();
    await see("How others will see you");
    await button("Keep editing").click();
  });
  await step("leaving asks about unsaved changes", async () => {
    confirmLeaving = false;
    await button("People").click();
    for (let i = 0; i < 20 && !dialogs.length; i++) await new Promise((r) => setTimeout(r, 100));
    if (!dialogs.some((d) => d.includes("without saving"))) throw new Error(`no warning was shown, now at ${page.url()}`);
    await see("let's set up your profile");
    confirmLeaving = true;
  });
  await step("save", async () => {
    await button("Save and see people").click();
    await page.waitForFunction(() => location.pathname === "/");
    await see("Rosa");
    await look("people");
    await button("My profile").click();
    await see("My Own Game");
    await look("me");
  });
  await step("view someone", async () => {
    await page.goto(SITE);
    await page.locator("select").fill("any");
    await see("people");
    // Theo is the only sample person with this hobby, and is in Indianapolis.
    await page.locator("input[type=search]").fill("running");
    await see("1 person");
    await page.locator(".people li a").click();
    await see("miles away");
    await look("person");
    await button("Back to people").click();
    await see("1 person");
    if ((await page.$eval("input[type=search]", (i) => i.value)) !== "running") throw new Error("the search was forgotten");
  });
  await step("filter people", async () => {
    await page.locator(".bar label:nth-child(2) select").fill("25");
    await see("Nobody matches all of that yet");
    await look("nobody");
    await button("Clear filters").click();
    await see("Theo");
    await button("Catan").click();
    await page.waitForFunction(() => !document.querySelector(".results[aria-busy=true]") && !document.querySelector(".results").innerText.includes("Theo"));
    await page.setViewport({ width: 390, height: 844 });
    await button("Filters (1)").click();
    await look("filters");
  });
  await step("log out and back in", async () => {
    await button("Log out").click();
    await see("Welcome back");
    await fill("Email", email);
    await fill("Password", "wrong password");
    await page.locator("form .primary").click();
    await see("don't match");
    await fill("Password", "correct horse");
    await page.locator("form .primary").click();
    await page.waitForSelector(".people");
  });
} catch (e) {
  console.log("failed");
  problems.push(String(e));
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/failed.png` });
} finally {
  await browser.close();
  // Their photo files are removed by the API's cleanup within ten minutes.
  docker("exec", "-T", "db", "psql", "-qU", "charmed", "charmed_dev", "-c", `delete from users where email = '${email}'`);
}
for (const p of problems) console.error(p);
console.log(problems.length ? "\nSomething is wrong." : "\nEverything works.");
process.exit(problems.length ? 1 : 0);
