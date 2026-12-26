// How many times Liqlip was installed (ARCHITECTURE §20): node scripts/installs.mjs
const r = await fetch("https://api.github.com/repos/prodbyEDDY/liqlip/releases/tags/installs");
if (r.status === 404) console.log("The counter starts with the next release.");
else if (!r.ok) throw new Error(`GitHub: ${r.status}`);
else console.log(`Installs: ${(await r.json()).assets.find((a) => a.name === "installed.txt")?.download_count ?? 0}`);
