use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use filigrane_appli::effacer_rapports;
use tauri::{App, Manager, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Environment, ICoreWebView2Environment11,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    take_pwstr, wait_with_pump, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

/// Ouvre la fenêtre décrite dans `tauri.conf.json`, sans envoi de rapport de plantage.
///
/// Quand WebView2 plante, il envoie par défaut un rapport à Microsoft. Tauri ne donne pas
/// accès au réglage qui l'empêche : l'environnement est donc créé ici.
pub fn ouvrir(app: &App) -> Result<(), Box<dyn Error>> {
    let config = &app.config().app.windows[0];
    let options = config.additional_browser_args.clone().unwrap_or_default();
    let environnement = environnement(&app.path().app_local_data_dir()?, options)?;
    if let Ok(dossier) = dossier_rapports(&environnement) {
        effacer_rapports(&dossier);
    }
    WebviewWindowBuilder::from_config(app, config)?
        .with_environment(environnement)
        .build()?;
    Ok(())
}

fn environnement(
    donnees: &Path,
    options_navigateur: String,
) -> Result<ICoreWebView2Environment, Box<dyn Error>> {
    let options = CoreWebView2EnvironmentOptions::default();
    let (envoi, reception) = mpsc::channel();
    // SAFETY: appels COM sur le fil de la fenêtre, avec des arguments qui vivent jusqu'au retour
    unsafe {
        // Tauri le fait aussi, mais plus tard. Déjà fait : sans effet.
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        options.set_additional_browser_arguments(options_navigateur);
        options.set_is_custom_crash_reporting_enabled(true);
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(donnees),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |code, environnement| {
                    let resultat = code.and_then(|()| environnement.ok_or(E_POINTER.into()));
                    // Le receveur attend juste en dessous
                    let _ = envoi.send(resultat);
                    Ok(())
                },
            )),
        )?;
    }
    Ok(wait_with_pump(reception)??)
}

fn dossier_rapports(environnement: &ICoreWebView2Environment) -> windows::core::Result<PathBuf> {
    let mut chemin = PWSTR::null();
    // SAFETY: WebView2 alloue la chaîne, `take_pwstr` la libère
    unsafe {
        environnement
            .cast::<ICoreWebView2Environment11>()?
            .FailureReportFolderPath(&mut chemin)?;
    }
    Ok(take_pwstr(chemin).into())
}
