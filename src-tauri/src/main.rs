// Pas de console derrière la fenêtre dans la version distribuée
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commandes;
mod fenetre;

use std::path::Path;

use filigrane_appli::{chemins_recus, Session};
use filigrane_core::{plafonner_memoire, Moteur};
use tauri::{DragDropEvent, Emitter, Manager, WindowEvent};

fn main() {
    plafonner_memoire();

    // Le moteur vit autant que le programme. S'il manque, l'interface l'explique.
    let session = Moteur::installe()
        .ok()
        .map(|m| Session::nouvelle(Box::leak(Box::new(m))));

    tauri::Builder::default()
        // En premier : un second lancement s'arrête là, après avoir transmis ses fichiers
        .plugin(tauri_plugin_single_instance::init(
            |app, arguments, dossier| {
                let arguments = arguments.into_iter().map(Into::into);
                commandes::ajouter_en_fond(app, chemins_recus(arguments, Path::new(&dossier)));
                if let Some(fenetre) = app.get_webview_window("main") {
                    // Sans gravité : au pire, la fenêtre reste derrière
                    let _ = fenetre.unminimize();
                    let _ = fenetre.show();
                    let _ = fenetre.set_focus();
                }
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(commandes::Application { session })
        .setup(|app| fenetre::ouvrir(app))
        .on_window_event(|fenetre, evenement| {
            let WindowEvent::DragDrop(depot) = evenement else {
                return;
            };
            let survol = matches!(
                depot,
                DragDropEvent::Enter { .. } | DragDropEvent::Over { .. }
            );
            // Un échec d'émission n'arrive qu'à la fermeture de la fenêtre
            let _ = fenetre.emit("survol", survol);
            if let DragDropEvent::Drop { paths, .. } = depot {
                commandes::ajouter_en_fond(fenetre.app_handle(), paths.clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commandes::etat_initial,
            commandes::parcourir,
            commandes::retirer,
            commandes::vider,
            commandes::lister,
            commandes::deplacer,
            commandes::definir_mot_de_passe,
            commandes::definir_zones,
            commandes::definir_pages,
            commandes::repeter_zones,
            commandes::effacer_zones,
            commandes::choisir_chemin,
            commandes::oublier_chemin,
            commandes::apercu,
            commandes::proteger,
            commandes::annuler,
            commandes::ouvrir_dossier,
            commandes::enregistrer_apparence,
            commandes::voir_licences,
        ])
        .run(tauri::generate_context!())
        .expect("la fenêtre n'a pas pu s'ouvrir");
}
