//! Commandes appelées par l'interface. Elle ne reçoit ni n'envoie de chemin.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use filigrane_appli::{
    chemins_recus, enregistrer_preferences, lire_preferences, Apparence, BilanVu, Choix, FichierVu,
    Message, Portee, Progression, Reglages, Repetition, Sens, Session,
};
use filigrane_core::Zone;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

pub struct Application {
    pub session: Option<Session>,
}

impl Application {
    pub fn session(&self) -> Result<&Session, Message> {
        self.session.as_ref().ok_or_else(|| {
            Message::nouveau(
                "moteur",
                "L'installation est incomplète. Réinstalle Filigrane.",
            )
        })
    }
}

type Reponse<T> = Result<T, Message>;

/// Exécute un travail long hors du fil de la fenêtre.
async fn en_fond<T: Send + 'static>(
    app: AppHandle,
    travail: impl FnOnce(&Session) -> Reponse<T> + Send + 'static,
) -> Reponse<T> {
    tauri::async_runtime::spawn_blocking(move || travail(app.state::<Application>().session()?))
        .await
        .unwrap_or_else(|_| {
            Err(Message::nouveau(
                "interne",
                "Une erreur inattendue est survenue.",
            ))
        })
}

/// Ajoute des fichiers venus de l'extérieur de la fenêtre, puis lui dit de relire la liste.
///
/// L'annonce ne porte pas la liste : des ajouts simultanés peuvent finir dans le désordre,
/// et la dernière annonce reçue n'aurait pas forcément la plus complète.
pub fn ajouter_en_fond(app: &AppHandle, chemins: Vec<PathBuf>) {
    if chemins.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(session) = app.state::<Application>().session() {
            session.ajouter(&chemins);
            // Un échec d'émission n'arrive qu'à la fermeture de la fenêtre
            let _ = app.emit("fichiers", ());
        }
    });
}

fn fichier_preferences(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("preferences.json"))
}

/// Rend les réglages de la dernière fois, et ajoute les fichiers passés au lancement.
#[tauri::command]
pub async fn etat_initial(app: AppHandle) -> Reponse<Apparence> {
    let apparence = fichier_preferences(&app)
        .map(|f| lire_preferences(&f))
        .unwrap_or_default();
    en_fond(app, |session| {
        session.recommencer();
        // Une seule fois : recharger la fenêtre ne doit pas ramener un fichier retiré
        static LUS: AtomicBool = AtomicBool::new(false);
        if !LUS.swap(true, Ordering::Relaxed) {
            let dossier = std::env::current_dir().unwrap_or_default();
            session.ajouter(&chemins_recus(std::env::args_os(), &dossier));
        }
        Ok(apparence)
    })
    .await
}

#[tauri::command]
pub async fn parcourir(app: AppHandle, fenetre: WebviewWindow) -> Reponse<Vec<FichierVu>> {
    let boite = app
        .dialog()
        .file()
        .set_parent(&fenetre)
        .set_title("Choisir des documents")
        .add_filter("PDF et photos", &["pdf", "jpg", "jpeg", "png"]);
    en_fond(app, move |session| {
        let choisis = boite.blocking_pick_files().unwrap_or_default();
        let chemins: Vec<_> = choisis.into_iter().filter_map(en_chemin).collect();
        Ok(session.ajouter(&chemins))
    })
    .await
}

fn en_chemin(choisi: FilePath) -> Option<PathBuf> {
    choisi.into_path().ok()
}

#[tauri::command]
pub fn retirer(etat: State<Application>, id: u32) -> Reponse<Vec<FichierVu>> {
    Ok(etat.session()?.retirer(id))
}

#[tauri::command]
pub fn vider(etat: State<Application>) -> Reponse<Vec<FichierVu>> {
    Ok(etat.session()?.vider())
}

#[tauri::command]
pub async fn definir_mot_de_passe(
    app: AppHandle,
    id: u32,
    mot_de_passe: String,
) -> Reponse<FichierVu> {
    en_fond(app, move |session| {
        session.definir_mot_de_passe(id, &mot_de_passe)
    })
    .await
}

#[tauri::command]
pub fn lister(etat: State<Application>) -> Reponse<Vec<FichierVu>> {
    Ok(etat.session()?.lister())
}

#[tauri::command]
pub fn deplacer(etat: State<Application>, id: u32, sens: Sens) -> Reponse<Vec<FichierVu>> {
    etat.session()?.deplacer(id, sens)
}

#[tauri::command]
pub fn definir_zones(
    etat: State<Application>,
    id: u32,
    page: u32,
    zones: Vec<Zone>,
) -> Reponse<FichierVu> {
    etat.session()?.definir_zones(id, page, &zones)
}

#[tauri::command]
pub fn definir_pages(etat: State<Application>, id: u32, pages: Vec<u32>) -> Reponse<FichierVu> {
    etat.session()?.definir_pages(id, &pages)
}

#[tauri::command]
pub fn repeter_zones(
    etat: State<Application>,
    id: u32,
    page: u32,
    portee: Portee,
) -> Reponse<Repetition> {
    etat.session()?.repeter_zones(id, page, portee)
}

#[tauri::command]
pub fn effacer_zones(etat: State<Application>, id: Option<u32>) -> Reponse<Vec<FichierVu>> {
    Ok(etat.session()?.effacer_zones(id))
}

fn lire_choix(quoi: &str) -> Reponse<Choix> {
    match quoi {
        "sortie" => Ok(Choix::Sortie),
        "logo" => Ok(Choix::Logo),
        "police" => Ok(Choix::Police),
        _ => Err(Message::nouveau(
            "interne",
            "Une erreur inattendue est survenue.",
        )),
    }
}

/// Renvoie le nom choisi, ou `None` si la boîte a été fermée.
#[tauri::command]
pub async fn choisir_chemin(
    app: AppHandle,
    fenetre: WebviewWindow,
    quoi: String,
) -> Reponse<Option<String>> {
    let choix = lire_choix(&quoi)?;
    let boite = app.dialog().file().set_parent(&fenetre);
    en_fond(app, move |session| {
        let choisi = match choix {
            Choix::Sortie => boite.set_title("Enregistrer dans").blocking_pick_folder(),
            Choix::Logo => boite
                .set_title("Choisir un logo")
                .add_filter("Images", &["png", "jpg", "jpeg"])
                .blocking_pick_file(),
            Choix::Police => boite
                .set_title("Choisir une police")
                .add_filter("Polices", &["ttf"])
                .blocking_pick_file(),
        };
        Ok(choisi
            .and_then(en_chemin)
            .and_then(|c| session.choisir(choix, Some(c))))
    })
    .await
}

#[tauri::command]
pub fn oublier_chemin(etat: State<Application>, quoi: String) -> Reponse<()> {
    etat.session()?.choisir(lire_choix(&quoi)?, None);
    Ok(())
}

#[tauri::command]
pub async fn apercu(
    app: AppHandle,
    id: u32,
    page: u32,
    reglages: Reglages,
    fin: bool,
) -> Reponse<Response> {
    en_fond(app, move |session| {
        session.apercu(id, page, &reglages, fin).map(Response::new)
    })
    .await
}

#[tauri::command]
pub async fn proteger(
    app: AppHandle,
    reglages: Reglages,
    reunis: Option<Vec<u32>>,
    canal: Channel<Progression>,
) -> Reponse<BilanVu> {
    en_fond(app, move |session| {
        session.proteger(&reglages, reunis.as_deref(), &mut |p| {
            // Sans fenêtre pour l'afficher, la progression est simplement perdue
            let _ = canal.send(p);
        })
    })
    .await
}

#[tauri::command]
pub fn annuler(etat: State<Application>) -> Reponse<()> {
    etat.session()?.annuler();
    Ok(())
}

#[tauri::command]
pub fn ouvrir_dossier(app: AppHandle, etat: State<Application>) -> Reponse<()> {
    match etat.session()?.dernier_resultat() {
        Some(fichier) => app
            .opener()
            .reveal_item_in_dir(fichier)
            .map_err(|_| Message::nouveau("acces", "Le dossier n'a pas pu être ouvert.")),
        None => Ok(()),
    }
}

/// Sans gravité en cas d'échec : les réglages de départ serviront la prochaine fois.
#[tauri::command]
pub fn enregistrer_apparence(app: AppHandle, apparence: Apparence) {
    if let Some(fichier) = fichier_preferences(&app) {
        let _ = enregistrer_preferences(&fichier, &apparence);
    }
}

#[tauri::command]
pub fn voir_licences(app: AppHandle) -> Reponse<()> {
    let echec = || Message::nouveau("acces", "Le fichier des licences n'a pas pu être ouvert.");
    let fichier = app
        .path()
        .resource_dir()
        .map_err(|_| echec())?
        .join("LICENCES-TIERCES.txt");
    app.opener()
        .open_path(fichier.to_string_lossy(), None::<&str>)
        .map_err(|_| echec())
}
