// General page: language, theme, startup, backup and updates. Behaviour
// follows PowerToys `Settings.UI/ViewModels/GeneralViewModel.cs` (startup,
// "run as administrator", backup/restore, manual update check).

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useRef, useState } from "react";
import { api, type ImportPreview, type Lang, type Theme } from "../api";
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

/** Lines of the import warning, one per privacy-relevant change. */
function warningLines(p: ImportPreview, t: (id: string, args?: Record<string, string | number>) => string): string[] {
  const lines: string[] = [];
  if (p.excluded_apps_removed.length > 0)
    lines.push(t("import-warn-excluded", { apps: p.excluded_apps_removed.join(", ") }));
  if (p.sync_enabled_on) lines.push(t("import-warn-sync"));
  if (p.sync_files_on) lines.push(t("import-warn-sync-files"));
  if (p.history_on) lines.push(t("import-warn-history"));
  if (p.persist_on) lines.push(t("import-warn-persist"));
  if (p.recipes_added > 0) lines.push(t("import-warn-recipes", { count: p.recipes_added }));
  if (p.snippets_added > 0) lines.push(t("import-warn-snippets", { count: p.snippets_added }));
  if (p.network_folders_dropped.length > 0)
    lines.push(t("import-warn-network", { folders: p.network_folders_dropped.join(", ") }));
  return lines;
}

/** Native modal (same pattern as `ConflictsDialog`) asking before a risky import. */
function ImportWarningsDialog(props: { preview: ImportPreview; onCancel: () => void; onConfirm: () => void }) {
  const { l10n } = useLocalization();
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const t = (id: string, args?: Record<string, string | number>) => l10n.getString(id, args);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);

  return (
    <dialog
      ref={ref}
      className="dialog import-warnings"
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault();
        props.onCancel();
      }}
    >
      <header className="dialog-header">
        <div>
          <h2 id={titleId} className="dialog-title">
            {t("import-warn-title")}
          </h2>
          <p className="dialog-desc">{t("import-warn-desc")}</p>
        </div>
      </header>
      <div className="dialog-body">
        <ul className="import-warnings-list">
          {warningLines(props.preview, t).map((line) => (
            <li key={line}>
              <bdi>{line}</bdi>
            </li>
          ))}
        </ul>
      </div>
      <footer className="dialog-actions">
        <Button onClick={props.onCancel}>{t("import-warn-cancel")}</Button>
        <Button variant="primary" onClick={props.onConfirm}>
          {t("import-warn-confirm")}
        </Button>
      </footer>
    </dialog>
  );
}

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

  // A file that weakens privacy (removes clipboard exclusions, turns sync on,
  // adds recipes...) is only imported after the user saw the list.
  const [pending, setPending] = useState<{ path: string; preview: ImportPreview } | null>(null);

  const runImport = async (path: string) => {
    try {
      replaceState(await api.importSettings(path));
      toast("info", l10n.getString("import-done"));
    } catch (e) {
      toast("error", errorText(e));
    }
  };

  const doImport = async () => {
    try {
      const path = await api.pickOpenPath(l10n.getString("file-filter"));
      if (!path) return;
      const preview = await api.previewImport(path);
      if (preview.has_warnings) setPending({ path, preview });
      else await runImport(path);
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
          hint={
            <>
              {l10n.getString("run-at-startup-hint")}
              {general.run_at_startup && state.startup_blocked && (
                <span className="text-error"> {l10n.getString("run-at-startup-blocked")}</span>
              )}
            </>
          }
          checked={general.run_at_startup}
          onChange={(run_at_startup) => updateGeneral({ run_at_startup })}
        />
        {!state.store && (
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
        )}
      </Group>

      {state.os === "windows" && (
        <Group title={l10n.getString("group-explorer")}>
          <SwitchRow
            icon={<ContextMenuIcon />}
            label={l10n.getString("windows11-menu")}
            hint={
              <>
                {l10n.getString(state.store ? "windows11-menu-hint-store" : "windows11-menu-hint")}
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
      {pending && (
        <ImportWarningsDialog
          preview={pending.preview}
          onCancel={() => setPending(null)}
          onConfirm={() => {
            const { path } = pending;
            setPending(null);
            void runImport(path);
          }}
        />
      )}

      <Group title={l10n.getString("group-updates")}>
        <Row
          icon={<UpdateIcon />}
          label={l10n.getString("current-version", { version: state.version })}
          hint={
            <span aria-live="polite">
              {update.kind === "idle" && l10n.getString(state.store ? "updates-hint-store" : "updates-hint")}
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
          {state.store ? null : update.kind === "available" ? (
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
