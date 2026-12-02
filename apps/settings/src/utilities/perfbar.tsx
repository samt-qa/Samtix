// The bar loads only the fonts and its own styles: the window is
// transparent around the rounded strip.
import { StrictMode } from "react";
import "../fonts.css";
import "./perfbar/perfbar.css";
import { utilApi } from "./api";
import { PerfBarApp } from "./perfbar/PerfBarApp";
import { mount } from "./shared";

const root = document.getElementById("root");
if (root) {
  mount(async () => {
    const startup = await utilApi.pbStartup();
    return (
      <StrictMode>
        <PerfBarApp startup={startup} />
      </StrictMode>
    );
  }, root).catch((e) => console.error(e));
}
