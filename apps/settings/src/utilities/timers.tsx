import { StrictMode } from "react";
import "../fonts.css";
import "../styles.css";
import "./utilities.css";
import { utilApi } from "./api";
import { TimersApp } from "./timers/TimersApp";
import { mount } from "./shared";

const root = document.getElementById("root");
if (root) {
  mount(async () => {
    const startup = await utilApi.tmStartup();
    return (
      <StrictMode>
        <TimersApp startup={startup} />
      </StrictMode>
    );
  }, root).catch((e) => console.error(e));
}
