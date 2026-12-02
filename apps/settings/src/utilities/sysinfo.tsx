import { StrictMode } from "react";
import "../fonts.css";
import "../styles.css";
import "./utilities.css";
import "./sysinfo/sysinfo.css";
import { utilApi } from "./api";
import { mount } from "./shared";
import { SystemInfoApp } from "./sysinfo/SystemInfoApp";

const root = document.getElementById("root");
if (root) {
  mount(async () => {
    const startup = await utilApi.siStartup();
    return (
      <StrictMode>
        <SystemInfoApp startup={startup} />
      </StrictMode>
    );
  }, root).catch((e) => console.error(e));
}
