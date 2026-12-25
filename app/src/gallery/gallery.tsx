// Every design part in every state, light beside dark, one section at a time: `gallery.html?section=JobRow`.
// Vite only; it is not part of the build and reaches no backend.

import { Stack } from "@ngtongsheng/design-system";
import { StrictMode, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { PARTS } from "./parts.ts";
import "../design/base.css";
import "./gallery.css";

const names = Object.keys(PARTS) as (keyof typeof PARTS)[];

const asked = new URLSearchParams(window.location.search).get("section");
const current = names.find((name) => name === asked) ?? names[0];
const Section = PARTS[current];

function Gallery() {
  // `pnpm screenshots` waits for this mark.
  useEffect(() => {
    // Lays the page out, so that the fonts it uses start to load.
    document.body.getBoundingClientRect();
    void document.fonts.ready.then(() => {
      document.documentElement.dataset.boardComplete = "true";
    });
  }, []);

  return (
    <>
      <Stack as="nav" direction="row" gap={8} wrap className="gallery-nav">
        {names.map((name) => (
          <a key={name} data-section={name} href={`?section=${name}`} aria-current={name === current && "page"}>
            {name}
          </a>
        ))}
      </Stack>
      <Stack as="main" direction="row" gap={16} align="start" className="gallery-main">
        {(["light", "dark"] as const).map((scheme) => (
          <Stack as="section" gap={16} key={scheme} className="gallery-theme" style={{ colorScheme: scheme }}>
            <h1>
              {current}, {scheme}
            </h1>
            <Section />
          </Stack>
        ))}
      </Stack>
    </>
  );
}

const root = document.getElementById("root");
if (!root) throw new Error("gallery.html has no #root element");
createRoot(root).render(
  <StrictMode>
    <Gallery />
  </StrictMode>,
);
