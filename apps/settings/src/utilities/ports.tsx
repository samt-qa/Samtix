import { StrictMode } from "react";
import "../fonts.css";
import "../styles.css";
import "./utilities.css";
import { utilApi } from "./api";
import { PortsApp } from "./ports/PortsApp";
import { mount } from "./shared";

const root = document.getElementById("root");
if (root) {
  mount(async () => {
    const startup = await utilApi.piStartup();
    return (
      <StrictMode>
        <PortsApp startup={startup} />
      </StrictMode>
    );
  }, root).catch((e) => console.error(e));
}
