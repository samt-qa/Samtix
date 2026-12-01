import { useLocalization } from "@fluent/react";
import { api } from "../api";
import { BrandMark, ExternalIcon } from "../components/Icons";
import { useStore } from "../store";

const POWERTOYS_URL = "https://github.com/microsoft/PowerToys";

export function AboutPage() {
  const { l10n } = useLocalization();
  const { state } = useStore();
  const link = (url: string, label: string) => (
    <button type="button" className="link" onClick={() => api.openUrl(url)}>
      {label}
      <ExternalIcon />
    </button>
  );
  return (
    <div className="page">
      <header className="about-hero">
        <BrandMark size={72} />
        <div>
          <h1 className="page-title">{l10n.getString("app-name")}</h1>
          <p className="page-desc">{l10n.getString("about-tagline")}</p>
          <p className="about-version">{l10n.getString("current-version", { version: state.version })}</p>
        </div>
      </header>

      <section className="group">
        <div className="group-body about-body">
          <p>{l10n.getString("about-privacy")}</p>
          <p>{l10n.getString("about-credits")}</p>
          <div className="about-links">
            {link(state.repository_url, l10n.getString("about-source"))}
            {link(`${state.repository_url}/blob/main/LICENSE`, l10n.getString("about-license"))}
            {link(POWERTOYS_URL, l10n.getString("about-powertoys"))}
          </div>
        </div>
      </section>
    </div>
  );
}
