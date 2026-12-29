// CesiumJS loads workers, assets and widgets from CESIUM_BASE_URL at runtime.
// Copy them from node_modules into public/cesium so no CDN or API key is needed.
import { cp, mkdir, rm } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const source = join(webRoot, "node_modules", "cesium", "Build", "Cesium");
const target = join(webRoot, "public", "cesium");

await rm(target, { recursive: true, force: true });
await mkdir(target, { recursive: true });

for (const folder of ["Assets", "ThirdParty", "Widgets", "Workers"]) {
  await cp(join(source, folder), join(target, folder), { recursive: true });
}

console.log("Cesium static assets copied to public/cesium");
