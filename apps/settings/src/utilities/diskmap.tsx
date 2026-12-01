import { StrictMode } from "react";
import "../fonts.css";
import "../styles.css";
import "./utilities.css";
import { utilApi } from "./api";
import { DiskMapApp } from "./diskmap/DiskMapApp";
import { mount } from "./shared";

const root = document.getElementById("root");
if (root) {
  mount(async () => {
    const startup = await utilApi.dmStartup();
    return (
      <StrictMode>
        <DiskMapApp startup={startup} />
      </StrictMode>
    );
  }, root).catch((e) => console.error(e));
}
