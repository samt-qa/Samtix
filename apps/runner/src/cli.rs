//! Command line of the runner.
//!
//! ```text
//! samtix                    start (or open settings if already running)
//! samtix --autostart        start silently (used by the Run key)
//! samtix --reload           tell the running instance general.json changed
//! samtix --reload <module>  tell it <module>.json changed
//! samtix --quit             ask the running instance to exit
//! samtix --uninstall        stop the running instance and remove what Samtix
//!                           registered (autostart, Explorer menu); used by
//!                           the uninstaller
//! ```

use samtix_core::ipc::IpcMessage;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cli {
    pub autostart: bool,
    pub no_elevate: bool,
    pub reload: Option<Option<String>>,
    pub quit: bool,
    pub uninstall: bool,
    pub open_page: Option<String>,
}

impl Cli {
    pub fn parse(args: &[String]) -> Self {
        let mut cli = Self::default();
        let mut it = args.iter().peekable();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--autostart" => cli.autostart = true,
                "--no-elevate" => cli.no_elevate = true,
                "--quit" => cli.quit = true,
                "--uninstall" => cli.uninstall = true,
                "--reload" => {
                    let module = it.next_if(|n| !n.starts_with("--")).cloned();
                    cli.reload = Some(module);
                }
                "--open-settings" => {
                    cli.open_page = Some(
                        it.next_if(|n| !n.starts_with("--"))
                            .cloned()
                            .unwrap_or_default(),
                    );
                }
                other => tracing::warn!("ignoring unknown argument {other}"),
            }
        }
        cli
    }

    /// Commands that only make sense against an already running runner.
    pub fn forward_only(&self) -> bool {
        self.quit || self.reload.is_some()
    }

    /// What a second launch sends to the first one.
    pub fn forward_message(&self) -> IpcMessage {
        if self.quit {
            IpcMessage::Quit
        } else if let Some(reload) = &self.reload {
            match reload {
                Some(module) => IpcMessage::ModuleSettingsChanged {
                    module: module.clone(),
                },
                None => IpcMessage::GeneralSettingsChanged,
            }
        } else if self.autostart {
            IpcMessage::Ping
        } else {
            IpcMessage::OpenSettings {
                page: self.open_page.clone().filter(|p| !p.is_empty()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Cli {
        Cli::parse(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn forwarding() {
        assert_eq!(
            p(&[]).forward_message(),
            IpcMessage::OpenSettings { page: None }
        );
        assert_eq!(
            p(&["--reload"]).forward_message(),
            IpcMessage::GeneralSettingsChanged
        );
        assert_eq!(
            p(&["--reload", "color_picker"]).forward_message(),
            IpcMessage::ModuleSettingsChanged {
                module: "color_picker".into()
            }
        );
        assert_eq!(p(&["--quit"]).forward_message(), IpcMessage::Quit);
        assert_eq!(p(&["--autostart"]).forward_message(), IpcMessage::Ping);
        assert!(p(&["--reload", "--no-elevate"]).no_elevate);
        assert!(!p(&["--autostart"]).forward_only());
        assert!(p(&["--uninstall"]).uninstall);
    }
}
