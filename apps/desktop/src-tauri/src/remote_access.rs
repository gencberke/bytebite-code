//! Only the locally bundled renderer can control this computer or a paired
//! environment. Remote peers supply data, never a WebView or a command name.
use bytebite_code_contracts::{
    RemoteClientAction, RemoteClientResult, RemoteHostAction, RemoteHostResult,
};
use bytebite_code_remote::{RemoteClient, RemoteHost};
use tauri::{AppHandle, Manager, Runtime, State, ipc::Invoke};

pub(super) fn local_only<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.webview().label() != "main" {
            invoke
                .resolver
                .reject("Local commands are unavailable in this window.");
            return true;
        }
        handler(invoke)
    }
}

#[tauri::command]
pub(super) async fn remote_host(
    app: AppHandle,
    host: State<'_, RemoteHost>,
    action: RemoteHostAction,
) -> Result<RemoteHostResult, String> {
    if matches!(action, RemoteHostAction::Allow) {
        return host.allow(&client(&app)?).await;
    }
    host.action(action).await
}

fn client(app: &AppHandle) -> Result<RemoteClient, String> {
    app.try_state::<RemoteClient>()
        .map(|client| client.inner().clone())
        .ok_or_else(|| "Local data is unavailable. Reopen ByteBite Code to reconnect.".into())
}

pub(super) fn active(app: &AppHandle) -> bool {
    app.try_state::<RemoteHost>()
        .is_some_and(|host| host.has_live_work())
}

#[tauri::command]
pub(super) async fn remote_client(
    app: AppHandle,
    host: State<'_, RemoteHost>,
    action: RemoteClientAction,
) -> Result<RemoteClientResult, String> {
    let client = client(&app)?;
    if matches!(action, RemoteClientAction::Join) {
        return client.join(&host).await;
    }
    client.action(action).await
}
