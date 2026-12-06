import { describe, expect, it } from "vitest";
import manifestRaw from "../public/manifest.json?raw";
import indexHtmlRaw from "../index.html?raw";
import appSource from "./App.tsx?raw";
import loginScreenSource from "./components/LoginScreen.tsx?raw";

/**
 * Contrato de marca: toda ruta `/fichero.ext` declarada en el manifest, el HTML
 * o los componentes debe resolver a un fichero real de `frontend/public/`.
 *
 * Los assets se descubren con `import.meta.glob` (no con `node:fs`) para no
 * cargar `@types/node` en el type-check de la app; ver
 * `docs/frontend-test-isolation.md`.
 */
const assetsByPath = import.meta.glob("/public/*.{png,jpg,jpeg,ico,svg,webp}");

const presentFiles: ReadonlySet<string> = new Set(
  Object.keys(assetsByPath).map((path) => path.slice(path.lastIndexOf("/") + 1)),
);

/** Ruta absoluta a un asset con extensión de imagen: `/icon-192x192.png`. */
const ASSET_REFERENCE = /\/[\w.-]+\.(?:png|jpe?g|ico|svg|webp)(?=[\s"'`)<>,;]|$)/gi;

function basename(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Nombres de fichero únicos referenciados por `source`. */
function referencedAssets(source: string): string[] {
  const matches = source.match(ASSET_REFERENCE) ?? [];
  return [...new Set(matches.map(basename))].sort();
}

/** Referencias de `source` que no corresponden a ningún fichero de `public/`. */
function orphanReferences(source: string): string[] {
  return referencedAssets(source).filter((name) => !presentFiles.has(name));
}

function expectNoOrphans(source: string, label: string): void {
  const orphans = orphanReferences(source);
  expect(
    orphans,
    `${label} referencia rutas que no existen en frontend/public/: ${orphans.join(", ")}`,
  ).toEqual([]);
}

describe("assets de marca", () => {
  it("el manifest sólo referencia assets presentes en public/", () => {
    expectNoOrphans(manifestRaw, "manifest.json");
  });

  it("App.tsx sólo referencia assets presentes en public/", () => {
    expectNoOrphans(appSource, "App.tsx");
  });

  it("LoginScreen.tsx sólo referencia assets presentes en public/", () => {
    expectNoOrphans(loginScreenSource, "LoginScreen.tsx");
  });

  it("index.html sólo referencia assets presentes en public/", () => {
    expectNoOrphans(indexHtmlRaw, "index.html");
  });

  it("theme-color de index.html coincide con theme_color del manifest", () => {
    const htmlThemeColor = /<meta\s+name="theme-color"\s+content="([^"]+)"/i.exec(
      indexHtmlRaw,
    )?.[1];
    const manifest = JSON.parse(manifestRaw) as { theme_color?: string };

    expect(htmlThemeColor?.toLowerCase()).toBe(manifest.theme_color?.toLowerCase());
  });

  it("declara un maskable de 512 junto al icono 'any'", () => {
    const icons = (JSON.parse(manifestRaw) as {
      icons?: Array<{ src: string; sizes?: string; purpose?: string }>;
    }).icons ?? [];
    const icons512 = icons.filter((icon) => icon.sizes === "512x512");
    const anyIcon = icons512.filter((icon) => icon.purpose === "any");
    const maskable = icons512.filter((icon) => icon.purpose === "maskable");

    expect(anyIcon).toHaveLength(1);
    expect(maskable).toHaveLength(1);
    expect(maskable[0].src).toBe("/icon-512-maskable.png");
    expect(presentFiles.has(basename(maskable[0].src))).toBe(true);
  });

  it("no combina propósitos en una sola entrada", () => {
    const icons = (JSON.parse(manifestRaw) as {
      icons?: Array<{ purpose?: string }>;
    }).icons ?? [];
    const combined = icons.filter((icon) => (icon.purpose ?? "").trim().includes(" "));

    expect(
      combined,
      `purpose combinado en: ${combined.map((icon) => icon.purpose).join(", ")}`,
    ).toEqual([]);
  });
});
