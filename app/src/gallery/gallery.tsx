// Every design part in every state, light beside dark, one section at a time: `gallery.html?section=JobRow`.
// Vite only; it is not part of the build and reaches no backend.

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { PARTS } from "./parts.ts";
import "../design/base.css";
import "./gallery.css";

const names = Object.keys(PARTS) as (keyof typeof PARTS)[];

const asked = new URLSearchParams(window.location.search).get("section");
const current = names.find((name) => name === asked) ?? names[0];
const Section = PARTS[current];

function Gallery() {
  return (
    <>
      <nav className="gallery-nav">
        {names.map((name) => (
          <a key={name} href={`?section=${name}`} aria-current={name === current && "page"}>
            {name}
          </a>
        ))}
      </nav>
      <main className="gallery-main">
        {(["light", "dark"] as const).map((scheme) => (
          <section key={scheme} className="gallery-theme" style={{ colorScheme: scheme }}>
            <h1>
              {current}, {scheme}
            </h1>
            <Section />
          </section>
        ))}
      </main>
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
