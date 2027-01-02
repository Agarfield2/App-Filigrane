import * as api from "./api";
import {
  type Apparence, type Bilan, type Fichier, type Saisie, type Usage,
  type Zone, ChoixPages, DernierSeulement, Envois, ZONES_BLOQUEES, aidePages, basculer, bilanRepetition, blocage, dateAffichee, dateDuJour, ecrirePages, lirePages,
  nombreOuRien, manquant, nombreZones, reprendrePages, reprendreZones, resumer, reunionActive,
} from "./etat";
import { creerVue } from "./vue";

const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E;
const champ = (id: string) => $<HTMLInputElement>(id);

let fichiers: Fichier[] = [];
let actif: number | null = null;
let page = 0;
let occupe = false;
let logo = false;
/** Dernier résultat de chaque fichier, effacé au traitement suivant. */
const resultats = new Map<number, { texte: string; echec: boolean }>();

// ---------- Réglages ----------

const lireUsage = () => document.querySelector<HTMLInputElement>("[name=usage]:checked")!.value as Usage;

function lireSaisie(): Saisie {
  return {
    motif: champ("motif").value,
    destinataire: champ("destinataire").value,
    date: dateAffichee(champ("date").value),
    libre: champ("libre").value,
  };
}

function lireApparence(): Apparence {
  const opacite = nombreOuRien(champ("opacite").value);
  const teinte = champ("teinte").value;
  return {
    usage: lireUsage(),
    teinte: teinte === "choix" ? champ("couleur").value : teinte,
    opacite: opacite === null ? null : opacite / 100,
    taille: nombreOuRien(champ("taille").value),
    espacement: Number(champ("espacement").value),
    angle: nombreOuRien(champ("angle").value),
    finesse: Number(champ("finesse").value),
    renforce: champ("renforce").checked,
    unique: champ("unique").checked,
    dessous: champ("dessous").checked,
  };
}

function afficherApparence(a: Apparence): void {
  document.querySelector<HTMLInputElement>(`[name=usage][value=${a.usage}]`)!.checked = true;
  const couleur = a.teinte.startsWith("#");
  champ("teinte").value = couleur ? "choix" : a.teinte;
  if (couleur) champ("couleur").value = a.teinte;
  champ("opacite").value = a.opacite === null ? "" : String(Math.round(a.opacite * 100));
  champ("taille").value = a.taille?.toString() ?? "";
  champ("angle").value = a.angle?.toString() ?? "";
  for (const [id, valeur] of [["espacement", a.espacement], ["finesse", a.finesse]] as const) {
    champ(id).value = String(valeur);
    // Une valeur absente de la liste laisserait le choix vide
    if (champ(id).value === "") champ(id).value = id === "espacement" ? "1" : "200";
  }
  champ("renforce").checked = a.renforce;
  champ("unique").checked = a.unique;
  champ("dessous").checked = a.dessous;
}

const DEPART: Apparence = {
  usage: "identite", teinte: "auto", opacite: null, taille: null, espacement: 1,
  angle: null, finesse: 200, renforce: false, unique: false, dessous: false,
};

// ---------- Aperçu ----------

const vue = creerVue({ surZoom: () => {
  // Plus de détails seulement une fois la page agrandie
  if (vue.zoom() > 1 !== fin) rafraichirApercu(300);
}, surZones: (zones) => changerZones(zones) });
/** Finesse du dernier aperçu demandé. */
let fin = false;
const cle = (id: number, numero: number) => `${id}:${numero}`;

interface DemandeApercu { id: number; page: number; reglages: api.Reglages; fin: boolean }
interface ApercuRecu { octets: ArrayBuffer; cle: string }

const apercus = new DernierSeulement<DemandeApercu, ApercuRecu>(
  // Les zones d'abord : un aperçu sans elles montrerait ce qu'elles cachent
  async (d) => (await envois.calmer(), { octets: await api.apercu(d.id, d.page, d.reglages, d.fin), cle: cle(d.id, d.page) }),
  (recu) => vue.montrer(recu.octets, recu.cle),
  (erreur) => vue.vider(api.lireErreur(erreur)),
);

// ---------- Zones masquées ----------

const envois = new Envois();
/** Dernier envoi de chaque page, avec les zones que le moteur a acceptées avant lui. */
const enAttente = new Map<string, { envoi: symbol; acceptees: Zone[] }>();
/** Une répétition ou un effacement est en cours. */
let zonesFigees = false;

const zonesDe = (id: number, numero: number) => fichiers.find((f) => f.id === id)?.zones[numero] ?? [];

function noterZones(id: number, numero: number, zones: Zone[]): void {
  fichiers = fichiers.map((f) => {
    if (f.id !== id) return f;
    const { [numero]: _, ...autres } = f.zones;
    return { ...f, zones: zones.length > 0 ? { ...autres, [numero]: zones } : autres };
  });
}

/** Affiche les zones tout de suite, puis les confie au moteur. */
function changerZones(zones: Zone[]): void {
  if (actif === null) return;
  const [id, numero, envoi] = [actif, page, Symbol()];
  const suivi = cle(id, numero);
  enAttente.set(suivi, { envoi, acceptees: enAttente.get(suivi)?.acceptees ?? zonesDe(id, numero) });
  noterZones(id, numero, zones);
  resultats.clear();
  apercus.oublier();
  envois.ajouter(async () => {
    const attente = enAttente.get(suivi)!;
    try {
      await api.definirZones(id, numero, zones);
      attente.acceptees = zones;
    } catch (erreur) {
      informer(api.lireErreur(erreur), true);
      throw erreur;
    } finally {
      const dernier = enAttente.get(suivi)!;
      dernier.acceptees = attente.acceptees;
      if (dernier.envoi === envoi) {
        enAttente.delete(suivi);
        noterZones(id, numero, dernier.acceptees);
      }
      afficher();
    }
  });
  afficher();
  rafraichirApercu();
}

/** Répète ou efface des zones, une fois les tracés précédents reçus par le moteur. */
function agirSurZones(action: () => Promise<Fichier[]>): void {
  zonesFigees = true;
  resultats.clear();
  afficher();
  envois.ajouter(async () => {
    try {
      const recus = await action();
      // Après l'attente : un fichier a pu être ajouté entre-temps
      fichiers = reprendreZones(fichiers, recus);
    } catch (erreur) {
      informer(api.lireErreur(erreur), true);
      throw erreur;
    } finally {
      zonesFigees = false;
      afficher();
      rafraichirApercu();
    }
  });
}

function repeter(portee: "pages" | "fichiers"): void {
  if (actif === null) return;
  const [id, numero] = [actif, page];
  agirSurZones(async () => {
    const { fichiers: liste, ignores } = await api.repeterZones(id, numero, portee);
    informer(bilanRepetition(ignores));
    return liste;
  });
}

function afficherZones(usage: Usage): void {
  const fichier = fichiers.find((f) => f.id === actif);
  const ici = fichier?.zones[page]?.length ?? 0;
  const figees = occupe || zonesFigees;
  $("zones").hidden = usage === "interne" || !fichier || nombreZones(fichier) === 0;
  $("zones-nombre").textContent = `${ici || "Aucune"} zone${ici > 1 ? "s" : ""} sur cette page`;
  $("repeter-pages").hidden = !fichier || fichier.pages < 2;
  $("repeter-fichiers").hidden = fichiers.length < 2;
  champ("repeter-pages").disabled = champ("repeter-fichiers").disabled = figees || ici === 0;
  champ("effacer-zones").disabled = champ("effacer-toutes").disabled = figees;
  $("zones-bloquees").hidden = usage === "identite" || !fichiers.some((f) => nombreZones(f) > 0);
}

// ---------- Pages gardées ----------

/** Saisies à corriger, par fichier : invalides, ou perdues par le moteur. Elles bloquent « Protéger ». */
const brouillons = new Map<number, string>();
const choixPages = new ChoixPages({ definir: api.definirPages, lister: api.lister }, {
  affiche: (id) => fichiers.some((f) => f.id === id),
  retablir(id, gardees) {
    if (gardees !== undefined) return noterPages(id, gardees);
    // Le moteur a peut-être un autre choix : bloquer jusqu'à ce qu'il en accepte un
    const fichier = fichiers.find((f) => f.id === id);
    if (fichier && !brouillons.has(id)) brouillons.set(id, ecrirePages(fichier.gardees, fichier.pages));
  },
});
/** Page pour laquelle le champ a été écrit. */
let cleChamp: string | null = null;

const estGardee = (f: Fichier, numero: number) => f.gardees?.includes(numero) ?? true;
const pagesInvalides = () => fichiers.find((f) => brouillons.has(f.id))?.nom ?? null;

function noterPages(id: number, gardees: number[] | null): void {
  fichiers = fichiers.map((f) => (f.id === id ? { ...f, gardees } : f));
}

/** Affiche le choix tout de suite, puis le confie au moteur. */
function changerPages({ id, pages: total }: Fichier, pages: number[]): void {
  const envoyer = choixPages.preparer(id, pages);
  brouillons.delete(id);
  noterPages(id, pages.length === total ? null : pages);
  resultats.clear();
  envois.ajouter(async () => {
    try {
      await envoyer();
    } catch (erreur) {
      informer(api.lireErreur(erreur), true);
      afficher();
      throw erreur;
    }
  });
  afficher();
}

function saisirPages(): void {
  const fichier = fichiers.find((f) => f.id === actif);
  if (!fichier) return;
  const texte = champ("pages-gardees").value;
  const pages = lirePages(texte, fichier.pages);
  if (pages) {
    changerPages(fichier, pages);
  } else {
    brouillons.set(fichier.id, texte);
    resultats.clear();
    afficher();
  }
}

function basculerPage(garder: boolean): void {
  const fichier = fichiers.find((f) => f.id === actif);
  if (!fichier) return;
  const pages = basculer(fichier, page, garder, brouillons.has(fichier.id));
  if (pages) changerPages(fichier, pages);
  else afficher();
}

/** Récrit le champ : une saisie invalide telle quelle, sinon le choix au propre. */
function ecrireChamp(fichier: Fichier): void {
  const texte = brouillons.get(fichier.id) ?? ecrirePages(fichier.gardees, fichier.pages);
  if (champ("pages-gardees").value !== texte) champ("pages-gardees").value = texte;
}

function quitterChamp(): void {
  const fichier = fichiers.find((f) => f.id === actif);
  if (fichier) ecrireChamp(fichier);
}

function afficherPages(usage: Usage): void {
  const fichier = fichiers.find((f) => f.id === actif);
  $("pages-avertissement").hidden = usage !== "interne" || fichiers.every((f) => f.gardees === null);
  $("choix-pages").hidden = !fichier || fichier.pages < 2;
  if (!fichier) {
    cleChamp = null;
    vue.retiree(false, "");
    return;
  }
  const ici = cle(fichier.id, page);
  const gardee = estGardee(fichier, page);
  const nombre = fichier.gardees?.length ?? fichier.pages;
  vue.retiree(!gardee, ici);
  champ("garder-page").checked = gardee;
  const invalide = brouillons.has(fichier.id);
  champ("garder-page").disabled = occupe || basculer(fichier, page, !gardee, invalide) === null;

  const saisie = champ("pages-gardees");
  // Jamais pendant la frappe, sauf si le champ parle maintenant d'une autre page
  if (document.activeElement !== saisie || cleChamp !== ici) ecrireChamp(fichier);
  cleChamp = ici;
  saisie.disabled = occupe;
  saisie.setAttribute("aria-invalid", String(invalide));
  $("pages-compte").textContent = invalide ? "" : `${nombre} sur ${fichier.pages}`;
  const erreur = invalide ? aidePages(fichier.pages) : "";
  // Récrire le même texte le ferait relire à chaque touche
  if ($("pages-erreur").textContent !== erreur) $("pages-erreur").textContent = erreur;
}

let minuterie: number | undefined;

function rafraichirApercu(delai = 0): void {
  clearTimeout(minuterie);
  minuterie = window.setTimeout(() => {
    const fichier = fichiers.find((f) => f.id === actif);
    const saisie = lireSaisie();
    const usage = lireUsage();
    const raison = fichier ? blocage({ fichiers: [fichier], saisie, usage, logo, reunir: false, pagesInvalides: null }) : null;
    if (!fichier || fichier.etat !== "pret" || raison) {
      apercus.oublier();
      vue.vider(fichier?.message ?? raison ?? "L'aperçu apparaîtra ici.");
      return;
    }
    vue.attendre("Préparation de l'aperçu…", cle(fichier.id, page));
    vue.decrire(`Aperçu de ${fichier.nom}, page ${page + 1}`);
    fin = vue.zoom() > 1;
    apercus.demander({ id: fichier.id, page, reglages: { saisie, apparence: lireApparence() }, fin });
  }, delai);
}

// ---------- Affichage ----------

function creer<K extends keyof HTMLElementTagNameMap>(
  balise: K, proprietes: Partial<HTMLElementTagNameMap[K]>, ...enfants: Node[]
): HTMLElementTagNameMap[K] {
  const element = Object.assign(document.createElement(balise), proprietes);
  element.append(...enfants);
  return element;
}

function detail(f: Fichier): HTMLElement {
  const resultat = resultats.get(f.id);
  if (resultat) {
    return creer("small", { textContent: resultat.texte, className: resultat.echec ? "erreur" : "fini" });
  }
  if (f.message) return creer("small", { textContent: f.message, className: "erreur" });
  if (f.photo && lireUsage() === "interne") {
    return creer("small", { textContent: "Photo : ignorée, ce choix n'accepte que les PDF" });
  }
  if (brouillons.has(f.id)) return creer("small", { textContent: "Pages à garder : à corriger", className: "erreur" });
  const nombre = f.gardees?.length ?? f.pages;
  const nature = f.photo ? "Photo" : `${nombre} page${nombre > 1 ? "s" : ""}${f.gardees ? ` sur ${f.pages}` : ""}`;
  const zones = nombreZones(f);
  const masquees = zones > 0 ? ` · ${zones} zone${zones > 1 ? "s" : ""} masquée${zones > 1 ? "s" : ""}` : "";
  return creer("small", { textContent: nature + masquees });
}

function ligneMotDePasse(f: Fichier): HTMLFormElement {
  const saisie = creer("input", { type: "password", placeholder: "Mot de passe", autocomplete: "off" });
  saisie.setAttribute("aria-label", `Mot de passe de ${f.nom}`);
  const formulaire = creer("form", { className: "mot-de-passe" },
    saisie, creer("button", { type: "submit", textContent: "Ouvrir", disabled: occupe }));
  formulaire.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!saisie.value) return;
    try {
      const ouvert = await api.definirMotDePasse(f.id, saisie.value);
      fichiers = fichiers.map((x) => (x.id === f.id ? ouvert : x));
      informer("Le résultat ne sera pas protégé par mot de passe.");
      selectionner(f.id);
    } catch (erreur) {
      fichiers = fichiers.map((x) => (x.id === f.id ? { ...x, message: api.lireErreur(erreur) } : x));
      afficher();
      document.querySelector<HTMLInputElement>(`[data-id="${f.id}"] input`)?.focus();
    }
  });
  return formulaire;
}

const enReunion = () => reunionActive(champ("reunir").checked, lireUsage(), fichiers);

/** Passe par les envois : « Protéger » attend ainsi le nouvel ordre. */
function deplacer(id: number, sens: "haut" | "bas"): void {
  resultats.clear();
  envois.ajouter(async () => {
    try {
      recevoir(await api.deplacer(id, sens));
    } catch (erreur) {
      informer(api.lireErreur(erreur), true);
      throw erreur;
    }
    // Le bouton suit son fichier ; au bout de la liste, l'autre prend le relais
    const boutons = [...document.querySelectorAll<HTMLButtonElement>(`[data-id="${id}"] .ordre button`)];
    const suivi = boutons.find((b) => b.dataset.sens === sens && !b.disabled) ?? boutons.find((b) => !b.disabled);
    suivi?.focus();
  });
}

function boutonsOrdre(f: Fichier, position: number): HTMLElement {
  const bouton = (sens: "haut" | "bas", signe: string, verbe: string, bout: boolean) => {
    const b = creer("button", { type: "button", textContent: signe, disabled: occupe || bout });
    b.setAttribute("aria-label", `${verbe} ${f.nom}`);
    b.dataset.sens = sens;
    b.addEventListener("click", () => deplacer(f.id, sens));
    return b;
  };
  return creer("div", { className: "ordre" },
    bouton("haut", "▲", "Monter", position === 0),
    bouton("bas", "▼", "Descendre", position === fichiers.length - 1));
}

function ligne(f: Fichier, position: number): HTMLLIElement {
  const reunir = enReunion();
  const choisir = creer("button", { type: "button", className: "choisir", title: f.nom },
    creer("span", { className: "nom", textContent: reunir ? `${position + 1}. ${f.nom}` : f.nom }), detail(f));
  if (f.id === actif) choisir.setAttribute("aria-current", "true");
  choisir.addEventListener("click", () => selectionner(f.id));
  const retirer = creer("button", { type: "button", className: "retirer", textContent: "✕", disabled: occupe });
  retirer.setAttribute("aria-label", `Retirer ${f.nom}`);
  retirer.addEventListener("click", () => tenter(async () => recevoir(await api.retirer(f.id))));
  const li = creer("li", { className: f.id === actif ? "actif" : "" }, choisir, retirer);
  li.dataset.id = String(f.id);
  if (reunir) {
    li.classList.add("range");
    retirer.before(boutonsOrdre(f, position));
  }
  if (f.etat === "mot_de_passe") li.append(ligneMotDePasse(f));
  return li;
}

function afficher(): void {
  $("fichiers").replaceChildren(...fichiers.map(ligne));
  $("liste-vide").hidden = fichiers.length > 0;
  $("vider").hidden = fichiers.length === 0 || occupe;

  const fichier = fichiers.find((f) => f.id === actif);
  $("pages").hidden = !fichier || fichier.pages < 2;
  if (fichier) {
    $("numero").textContent = `${page + 1} / ${fichier.pages}`;
    champ("precedente").disabled = page === 0;
    champ("suivante").disabled = page + 1 >= fichier.pages;
  }
  afficherReglages();
}

function afficherReglages(): void {
  const usage = lireUsage();
  $("avertissement").hidden = usage === "identite";
  document.querySelectorAll<HTMLElement>(".interne").forEach((e) => (e.hidden = usage !== "interne"));
  document.querySelectorAll<HTMLElement>(".identite").forEach((e) => (e.hidden = usage !== "identite"));
  if (usage === "interne") vue.masquage(false);
  afficherZones(usage);
  afficherPages(usage);
  if (actif === null) {
    vue.zones([], "", false);
  } else {
    vue.zones(zonesDe(actif, page), cle(actif, page), usage === "identite" && !occupe && !zonesFigees);
  }
  $("bloc-couleur").hidden = champ("teinte").value !== "choix";
  $("nom-taille").textContent = logo && usage === "interne" ? "Largeur (points)" : "Taille (points)";

  $("reunion").hidden = usage !== "identite" || fichiers.length < 2;
  champ("reunir").disabled = occupe;
  const reunir = enReunion();
  $("reunion-manquant").textContent = (reunir && manquant(fichiers)) || "";
  const raison = blocage({ fichiers, saisie: lireSaisie(), usage, logo, reunir, pagesInvalides: pagesInvalides() });
  champ("proteger").disabled = occupe || raison !== null;
  champ("proteger").title = raison ?? "";
  $<HTMLFieldSetElement>("reglages").disabled = occupe;
  champ("parcourir").disabled = occupe;
  $("depot").classList.toggle("occupe", occupe);
  document.querySelectorAll<HTMLButtonElement>(".actions .choix button").forEach((b) => (b.disabled = occupe));
  $("annuler").hidden = !occupe;
  $("proteger").hidden = occupe;
  $("progression").hidden = !occupe;
}

function informer(texte: string, erreur = false): void {
  $("etat").textContent = texte;
  $("etat").classList.toggle("erreur", erreur);
}

/** Exécute une action et affiche son erreur éventuelle. */
async function tenter(action: () => Promise<void>): Promise<void> {
  try {
    await action();
  } catch (erreur) {
    informer(api.lireErreur(erreur), true);
  }
}

function selectionner(id: number | null, numero = 0): void {
  if (id !== actif) vue.remettreZoom();
  actif = id;
  page = numero;
  afficher();
  rafraichirApercu();
}

function recevoir(liste: Fichier[]): void {
  const connus = new Set(fichiers.map((f) => f.id));
  const nouveau = liste.find((f) => !connus.has(f.id));
  // Cette liste a pu partir du moteur avant le dernier changement de zones ou de pages
  fichiers = reprendrePages(reprendreZones(liste, fichiers), fichiers);
  const restants = new Set(liste.map((f) => f.id));
  for (const id of connus) {
    if (restants.has(id)) continue;
    brouillons.delete(id);
    choixPages.oublier(id);
  }
  if (nouveau) selectionner(nouveau.id);
  else if (!liste.some((f) => f.id === actif)) selectionner(liste[0]?.id ?? null);
  else afficher();
}

// ---------- Traitement ----------

/** « Annuler » a été demandé pendant le traitement en cours. */
let annulation = false;

async function proteger(): Promise<void> {
  if (occupe || champ("proteger").disabled) return;
  occupe = true;
  annulation = false;
  resultats.clear();
  $("ouvrir").hidden = true;
  informer("Préparation…");
  afficher();
  $("annuler").focus();

  const barre = $<HTMLProgressElement>("progression");
  barre.removeAttribute("value");
  let pages = 0;
  const nom = (id: number) => fichiers.find((f) => f.id === id)?.nom ?? "";
  try {
    // Jamais de résultat auquel il manquerait une zone tracée ou un choix de pages
    await envois.attendre();
    const reunir = enReunion();
    let commence = false;
    const rien: Bilan = { reussis: 0, echecs: 0, ignores: 0, annule: true, reuni: null };
    const bilan = annulation ? rien : await api.proteger({ saisie: lireSaisie(), apparence: lireApparence() }, reunir ? fichiers.map((f) => f.id) : null, (p) => {
      // Le moteur oublie une annulation reçue avant qu'il commence
      if (annulation && !commence) void api.annuler();
      commence = true;
      switch (p.type) {
        case "debut":
          pages = p.pages;
          informer(nom(p.id));
          break;
        case "page":
          barre.max = pages;
          barre.value = p.page;
          informer(`${nom(p.id)} : page ${p.page} sur ${pages}`);
          break;
        case "fini":
          resultats.set(p.id, { texte: `✓ ${p.nom}`, echec: false });
          afficher();
          break;
        case "echec":
          resultats.set(p.id, { texte: p.message.texte, echec: true });
          afficher();
          break;
      }
    });
    informer(resumer(bilan, reunir), bilan.echecs > 0);
    $("ouvrir").hidden = bilan.reussis === 0;
  } catch (erreur) {
    informer(api.lireErreur(erreur), true);
    // La liste affichée n'était pas celle du moteur : montrer la bonne
    if (api.estListeChangee(erreur)) await tenter(async () => recevoir(await api.lister()));
  }
  occupe = false;
  afficher();
  ($("ouvrir").hidden ? $("proteger") : $("ouvrir")).focus();
}

// ---------- Branchements ----------

const LIBELLES: Record<api.Quoi, string> = {
  sortie: "À côté de l'original", logo: "Choisir…", police: "Choisir…",
};

function noterChemin(quoi: api.Quoi, nom: string | null): void {
  const bouton = document.querySelector<HTMLButtonElement>(`[data-choisir=${quoi}]`)!;
  bouton.textContent = nom ?? LIBELLES[quoi];
  document.querySelector<HTMLElement>(`[data-oublier=${quoi}]`)!.hidden = nom === null;
  if (quoi === "logo") logo = nom !== null;
  afficherReglages();
  if (quoi !== "sortie") rafraichirApercu();
}

let sauvegarde: number | undefined;

function reglagesChanges(delai: number): void {
  resultats.clear();
  afficher();
  rafraichirApercu(delai);
  clearTimeout(sauvegarde);
  sauvegarde = window.setTimeout(() => void api.enregistrerApparence(lireApparence()), 500);
}

$("formulaire").addEventListener("submit", (e) => {
  e.preventDefault();
  void proteger();
});
$("reglages").addEventListener("input", () => reglagesChanges(300));
$("defaut").addEventListener("click", () => {
  afficherApparence({ ...DEPART, usage: lireUsage() });
  champ("libre").value = "";
  reglagesChanges(0);
});
let boiteOuverte = false;
// Toute la zone ouvre la boîte ; le bouton reste là pour le clavier
$("depot").addEventListener("click", (e) => {
  if (occupe || boiteOuverte || (e.target as HTMLElement).closest("#a-propos")) return;
  boiteOuverte = true;
  void tenter(async () => recevoir(await api.parcourir())).finally(() => (boiteOuverte = false));
});
$("reunir").addEventListener("change", () => {
  resultats.clear();
  afficher();
});
$("vider").addEventListener("click", () => tenter(async () => recevoir(await api.vider())));
$("annuler").addEventListener("click", () => tenter(async () => {
  annulation = true;
  informer("Annulation…");
  await api.annuler();
}));
$("ouvrir").addEventListener("click", () => tenter(api.ouvrirDossier));
$("a-propos").addEventListener("click", () => $<HTMLDialogElement>("infos").showModal());
$("fermer").addEventListener("click", () => $<HTMLDialogElement>("infos").close());
$("licences").addEventListener("click", () => tenter(api.voirLicences));
$("zones-bloquees").querySelector("span")!.textContent = ZONES_BLOQUEES;
$("repeter-pages").addEventListener("click", () => repeter("pages"));
$("repeter-fichiers").addEventListener("click", () => repeter("fichiers"));
$("effacer-zones").addEventListener("click", () => {
  const id = actif;
  if (id !== null) agirSurZones(() => api.effacerZones(id));
});
$("effacer-toutes").addEventListener("click", () => agirSurZones(() => api.effacerZones(null)));
$("precedente").addEventListener("click", () => selectionner(actif, page - 1));
$("suivante").addEventListener("click", () => selectionner(actif, page + 1));
$("garder-page").addEventListener("change", () => basculerPage(champ("garder-page").checked));
$("pages-gardees").addEventListener("input", saisirPages);
// « change » pour Entrée ; « blur » aussi, car le choix a pu être refusé depuis
$("pages-gardees").addEventListener("change", quitterChamp);
$("pages-gardees").addEventListener("blur", quitterChamp);
document.querySelectorAll<HTMLElement>("[data-choisir]").forEach((bouton) => {
  const quoi = bouton.dataset.choisir as api.Quoi;
  bouton.addEventListener("click", () => tenter(async () => {
    const nom = await api.choisirChemin(quoi);
    if (nom !== null) noterChemin(quoi, nom);
  }));
});
document.querySelectorAll<HTMLElement>("[data-oublier]").forEach((bouton) => {
  const quoi = bouton.dataset.oublier as api.Quoi;
  bouton.addEventListener("click", () => tenter(async () => {
    await api.oublierChemin(quoi);
    noterChemin(quoi, null);
  }));
});

champ("date").value = dateDuJour();
const annonces = new DernierSeulement<null, Fichier[]>(
  api.lister, recevoir, (erreur) => informer(api.lireErreur(erreur), true),
);
void api.surFichiers(() => annonces.demander(null));
void api.surSurvol((survol) => document.body.classList.toggle("survol", survol));
void tenter(async () => {
  afficherApparence(await api.etatInitial());
  // Un autre lancement a pu ajouter des fichiers entre-temps
  annonces.demander(null);
});
afficher();
