// General page: language, theme, startup, backup and updates. Behaviour
// follows PowerToys `Settings.UI/ViewModels/GeneralViewModel.cs` (startup,
// "run as administrator", backup/restore, manual update check).

import { useLocalization } from "@fluent/react";
import { useState } from "react";
import { api, type Lang, type Theme } from "../api";
import { Button, Group, Row, Segmented, SwitchRow } from "../components/Controls";
import {
  ContextMenuIcon,
  ExportIcon,
  ExternalIcon,
  FolderIcon,
  ImportIcon,
  LanguageIcon,
  PaletteIcon,
  PowerIcon,
  ShieldIcon,
  UpdateIcon,
} from "../components/Icons";
import { normalizeLang } from "../i18n";
import { useStore } from "../store";
import { compareVersions } from "../version";

type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "latest" }
  | { kind: "available"; version: string; url: string }
  | { kind: "failed" };

export function GeneralPage() {
  const { l10n } = useLocalization();
  const { state, updateGeneral, replaceState, toast } = useStore();
  const { general, runtime } = state;
  const [update, setUpdate] = useState<UpdateState>({ kind: "idle" });
  const errorText = (e: unknown) => l10n.getString("action-failed", { error: String(e) });

  const doExport = async () => {
    try {
      const path = await api.pickSavePath(l10n.getString("file-filter"));
      if (!path) return;
      await api.exportSettings(path);
      toast("info", l10n.getString("export-done"));
    } catch (e) {
      toast("error", errorText(e));
    }
  };

  const doImport = async () => {
    try {
      const path = await api.pickOpenPath(l10n.getString("file-filter"));
      if (!path) return;
      replaceState(await api.importSettings(path));
      toast("info", l10n.getString("import-done"));
    } catch (e) {
      toast("error", errorText(e));
    }
  };

  const checkUpdates = async () => {
    setUpdate({ kind: "checking" });
    try {
      const res = await fetch(state.releases_api_url, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) throw new Error(String(res.status));
      const rel = (await res.json()) as { tag_name?: string; html_url?: string };
      const latest = (rel.tag_name ?? "").replace(/^v/, "");
      if (latest && rel.html_url && compareVersions(latest, state.version) > 0) {
        setUpdate({ kind: "available", version: latest, url: rel.html_url });
      } else {
        setUpdate({ kind: "latest" });
      }
    } catch {
      setUpdate({ kind: "failed" });
    }
  };

  const elevatedNow = runtime.runner?.elevated;
  const menuState = runtime.runner?.explorer_menu?.state;

  return (
    <div className="page">
      <header className="page-header">
        <h1 className="page-title">{l10n.getString("nav-general")}</h1>
        <p className="page-desc">{l10n.getString("general-desc")}</p>
      </header>

      <Group title={l10n.getString("group-appearance")}>
        <Row icon={<LanguageIcon />} label={l10n.getString("language-label")} hint={l10n.getString("language-hint")}>
          <Segmented<Lang>
            label={l10n.getString("language-label")}
            value={normalizeLang(general.language)}
            options={[
              // Each language is named in itself, so it can be found from either UI.
              { value: "ar", label: l10n.getString("language-ar") },
              { value: "en", label: l10n.getString("language-en") },
            ]}
            onChange={(language) => updateGeneral({ language })}
          />
        </Row>
        <Row icon={<PaletteIcon />} label={l10n.getString("theme-label")} hint={l10n.getString("theme-hint")}>
          <Segmented<Theme>
            label={l10n.getString("theme-label")}
            value={general.theme}
            options={[
              { value: "system", label: l10n.getString("theme-system") },
              { value: "light", label: l10n.getString("theme-light") },
              { value: "dark", label: l10n.getString("theme-dark") },
            ]}
            onChange={(theme) => updateGeneral({ theme })}
          />
        </Row>
      </Group>

      <Group title={l10n.getString("group-startup")}>
        <SwitchRow
          icon={<PowerIcon />}
          label={l10n.getString("run-at-startup")}
          hint={l10n.getString("run-at-startup-hint")}
          checked={general.run_at_startup}
          onChange={(run_at_startup) => updateGeneral({ run_at_startup })}
        />
        <SwitchRow
          icon={<ShieldIcon />}
          label={l10n.getString("run-elevated")}
          hint={
            <>
              {l10n.getString("run-elevated-hint")}
              {elevatedNow !== undefined && (
                <span className="badge" data-on={elevatedNow}>
                  {l10n.getString(elevatedNow ? "elevated-now" : "not-elevated-now")}
                </span>
              )}
            </>
          }
          checked={general.run_elevated}
          onChange={(run_elevated) => updateGeneral({ run_elevated })}
        />
      </Group>

      {state.os === "windows" && (
        <Group title={l10n.getString("group-explorer")}>
          <SwitchRow
            icon={<ContextMenuIcon />}
            label={l10n.getString("windows11-menu")}
            hint={
              <>
                {l10n.getString("windows11-menu-hint")}
                {general.windows11_menu && menuState && menuState !== "off" && (
                  <span
                    className="badge"
                    data-on={menuState === "active"}
                    title={runtime.runner?.explorer_menu?.detail}
                  >
                    {l10n.getString(`windows11-menu-${menuState}`)}
                  </span>
                )}
              </>
            }
            checked={general.windows11_menu !== false}
            onChange={(windows11_menu) => updateGeneral({ windows11_menu })}
          />
        </Group>
      )}

      <Group title={l10n.getString("group-backup")}>
        <Row
          icon={<FolderIcon />}
          label={l10n.getString("config-folder")}
          hint={
            <bdi dir="ltr" className="path">
              {state.config_dir}
            </bdi>
          }
        >
          <Button onClick={() => api.openConfigDir().catch((e) => toast("error", errorText(e)))}>
            {l10n.getString("config-folder-open")}
          </Button>
        </Row>
        <Row icon={<ExportIcon />} label={l10n.getString("export-label")} hint={l10n.getString("export-hint")}>
          <Button onClick={doExport}>{l10n.getString("export-button")}</Button>
        </Row>
        <Row icon={<ImportIcon />} label={l10n.getString("import-label")} hint={l10n.getString("import-hint")}>
          <Button onClick={doImport}>{l10n.getString("import-button")}</Button>
        </Row>
      </Group>

      <Group title={l10n.getString("group-updates")}>
        <Row
          icon={<UpdateIcon />}
          label={l10n.getString("current-version", { version: state.version })}
          hint={
            <span aria-live="polite">
              {update.kind === "idle" && l10n.getString("updates-hint")}
              {update.kind === "checking" && l10n.getString("updates-checking")}
              {update.kind === "latest" && l10n.getString("updates-latest")}
              {update.kind === "failed" && <span className="text-error">{l10n.getString("updates-failed")}</span>}
              {update.kind === "available" && (
                <strong className="text-accent">
                  {l10n.getString("updates-available", { version: update.version })}
                </strong>
              )}
            </span>
          }
        >
          {update.kind === "available" ? (
            <Button variant="primary" onClick={() => api.openUrl(update.url)}>
              {l10n.getString("updates-download")}
              <ExternalIcon />
            </Button>
          ) : (
            <Button onClick={checkUpdates} disabled={update.kind === "checking"}>
              {l10n.getString("updates-check")}
            </Button>
          )}
        </Row>
      </Group>
    </div>
  );
}
