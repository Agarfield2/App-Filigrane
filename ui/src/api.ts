// Appels au moteur. Les fichiers y sont désignés par un numéro, jamais par un chemin.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Apparence, Bilan, Fichier, Saisie, Zone } from "./etat";

export interface Message {
  code: string;
  texte: string;
}
export interface Reglages {
  saisie: Saisie;
  apparence: Apparence;
}
export type Progression =
  | { type: "debut"; id: number; pages: number }
  | { type: "page"; id: number; page: number }
  | { type: "fini"; id: number; nom: string }
  | { type: "echec"; id: number; message: Message };
export type Quoi = "sortie" | "logo" | "police";

export const etatInitial = () => invoke<Apparence>("etat_initial");
export const parcourir = () => invoke<Fichier[]>("parcourir");
export const retirer = (id: number) => invoke<Fichier[]>("retirer", { id });
export const lister = () => invoke<Fichier[]>("lister");
export const deplacer = (id: number, sens: "haut" | "bas") => invoke<Fichier[]>("deplacer", { id, sens });
export const vider = () => invoke<Fichier[]>("vider");
export const definirMotDePasse = (id: number, motDePasse: string) =>
  invoke<Fichier>("definir_mot_de_passe", { id, motDePasse });
export const choisirChemin = (quoi: Quoi) => invoke<string | null>("choisir_chemin", { quoi });
export const oublierChemin = (quoi: Quoi) => invoke<void>("oublier_chemin", { quoi });
/** `fin` : à la finesse du résultat, pour zoomer. */
export const apercu = (id: number, page: number, reglages: Reglages, fin: boolean) =>
  invoke<ArrayBuffer>("apercu", { id, page, reglages, fin });
export const definirZones = (id: number, page: number, zones: Zone[]) =>
  invoke<Fichier>("definir_zones", { id, page, zones });
/** Pages à garder, numérotées dès 0. */
export const definirPages = (id: number, pages: number[]) => invoke<Fichier>("definir_pages", { id, pages });
export const repeterZones = (id: number, page: number, portee: "pages" | "fichiers") =>
  invoke<{ fichiers: Fichier[]; ignores: number }>("repeter_zones", { id, page, portee });
/** `null` : les zones de tous les fichiers. */
export const effacerZones = (id: number | null) => invoke<Fichier[]>("effacer_zones", { id });
export const annuler = () => invoke<void>("annuler");
export const ouvrirDossier = () => invoke<void>("ouvrir_dossier");
export const voirLicences = () => invoke<void>("voir_licences");
export const enregistrerApparence = (apparence: Apparence) =>
  invoke<void>("enregistrer_apparence", { apparence });

/** `reunis` : fichiers affichés, dans l'ordre, pour un seul PDF ; `null` pour un PDF par fichier. */
export function proteger(
  reglages: Reglages, reunis: number[] | null, suivre: (p: Progression) => void,
): Promise<Bilan> {
  const canal = new Channel<Progression>();
  canal.onmessage = suivre;
  return invoke<Bilan>("proteger", { reglages, reunis, canal });
}

/** Des fichiers sont arrivés par glisser-déposer ou depuis l'Explorateur : relire la liste. */
export const surFichiers = (action: () => void) => listen("fichiers", action);
export const surSurvol = (action: (survol: boolean) => void) =>
  listen<boolean>("survol", (e) => action(e.payload));

/** Texte à afficher pour une erreur, attendue ou non. */
export function lireErreur(erreur: unknown): string {
  const message = erreur as Partial<Message> | null;
  return typeof message?.texte === "string" ? message.texte : "Une erreur inattendue est survenue.";
}

export const estListeChangee = (erreur: unknown) =>
  (erreur as Partial<Message> | null)?.code === "liste";
