//! Windows side of [`crate::store`]: the package's startup task.

use ::windows::ApplicationModel::Activation::ActivationKind;
use ::windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use ::windows::core::HSTRING;

use crate::store::STARTUP_TASK_ID;
use crate::{PlatformError, Result};

fn os(e: ::windows::core::Error) -> PlatformError {
    PlatformError::Os(e.message())
}

/// Run `f` with the startup task on a thread of its own: waiting for WinRT
/// on a UI thread could block it.
fn with_task<T: Send + 'static>(
    f: impl FnOnce(&StartupTask) -> ::windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    std::thread::Builder::new()
        .name("startup-task".into())
        .spawn(move || {
            let task = StartupTask::GetAsync(&HSTRING::from(STARTUP_TASK_ID))?.join()?;
            f(&task)
        })?
        .join()
        .map_err(|_| PlatformError::Os("the startup task thread failed".into()))?
        .map_err(os)
}

fn is_on(s: StartupTaskState) -> bool {
    s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy
}

pub(crate) fn startup_enabled() -> Result<bool> {
    with_task(StartupTask::State).map(is_on)
}

/// Turn the startup task on or off. Windows refuses to turn it on after the
/// user turned it off in its own startup list.
pub(crate) fn set_startup(on: bool) -> Result<()> {
    let state = with_task(move |t| {
        if on {
            t.RequestEnableAsync()?.join()
        } else {
            t.Disable()?;
            t.State()
        }
    })?;
    if is_on(state) == on {
        Ok(())
    } else {
        Err(PlatformError::Os(format!(
            "Windows kept the startup task in state {}",
            state.0
        )))
    }
}

pub fn startup_blocked() -> bool {
    with_task(StartupTask::State).is_ok_and(|s| {
        s == StartupTaskState::DisabledByUser || s == StartupTaskState::DisabledByPolicy
    })
}

pub fn started_at_sign_in() -> bool {
    AppInstance::GetActivatedEventArgs()
        .and_then(|a| a.Kind())
        .is_ok_and(|k| k == ActivationKind::StartupTask)
}
