// Règles de l'interface, sans accès à la page : testées dans etat.test.ts.

export type Usage = "identite" | "interne";

/** Rectangle masqué, en parts de la page : (0, 0) en haut à gauche, (1, 1) en bas à droite. */
export interface Zone { x0: number; y0: number; x1: number; y1: number }

export interface Fichier {
  id: number;
  nom: string;
  photo: boolean;
  pages: number;
  etat: "pret" | "mot_de_passe" | "erreur";
  message: string | null;
  /** Zones de chaque page, numérotée dès 0. */
  zones: Record<number, Zone[]>;
  /** Pages gardées, triées et numérotées dès 0 ; `null` : toutes. */
  gardees: number[] | null;
}

export interface Saisie {
  motif: string;
  destinataire: string;
  date: string;
  libre: string;
}

export interface Apparence {
  usage: Usage;
  teinte: string;
  opacite: number | null;
  taille: number | null;
  espacement: number;
  angle: number | null;
  finesse: number;
  renforce: boolean;
  unique: boolean;
  dessous: boolean;
}

export interface Bilan {
  reussis: number;
  echecs: number;
  ignores: number;
  annule: boolean;
  /** Nom du PDF unique, si les fichiers ont été réunis. */
  reuni: string | null;
}

/** Ce qui empêche « Autre PDF » tant qu'il reste des zones. */
export const ZONES_BLOQUEES =
  "Les zones masquées demandent le choix « Pièce d'identité, justificatif ». Reviens à ce choix ou efface-les.";

interface Situation {
  fichiers: Fichier[];
  saisie: Saisie;
  usage: Usage;
  logo: boolean;
  /** Voir `reunionActive`. */
  reunir: boolean;
  /** Nom du premier fichier dont la saisie des pages est à corriger. */
  pagesInvalides: string | null;
}

/** Vrai si le prochain traitement donnera un seul PDF. */
export const reunionActive = (coche: boolean, usage: Usage, fichiers: Fichier[]) =>
  coche && usage === "identite" && fichiers.length > 1;

/** Fichier qui manquerait au PDF réuni, avec ce qu'il faut faire. */
export function manquant(fichiers: Fichier[]): string | null {
  const fichier = fichiers.find((f) => f.etat !== "pret");
  if (!fichier) return null;
  return fichier.etat === "mot_de_passe"
    ? `Saisis le mot de passe de ${fichier.nom}, ou retire-le.`
    : `Retire ${fichier.nom} : il est illisible.`;
}

/** Explique ce qui manque pour protéger, ou `null` si tout est prêt. */
export function blocage({ fichiers, saisie, usage, logo, reunir, pagesInvalides }: Situation): string | null {
  if (fichiers.length === 0) return "Ajoute un fichier pour commencer.";
  const compatibles = fichiers.filter((f) => usage === "identite" || !f.photo);
  // Photos comprises : leurs zones ne doivent pas se perdre sans prévenir
  if (usage === "interne" && fichiers.some((f) => nombreZones(f) > 0)) {
    return ZONES_BLOQUEES;
  }
  if (compatibles.length === 0) return "« Autre PDF » n'accepte que les PDF.";
  const absent = reunir ? manquant(fichiers) : null;
  if (absent) return absent;
  if (pagesInvalides !== null) return `Corrige les pages à garder de ${pagesInvalides}.`;
  if (!compatibles.some((f) => f.etat === "pret")) {
    return compatibles.some((f) => f.etat === "mot_de_passe")
      ? "Saisis le mot de passe du PDF."
      : "Aucun fichier utilisable dans la liste.";
  }
  const texte = [saisie.motif, saisie.destinataire, saisie.libre].some((t) => t.trim() !== "");
  if (!texte && !(logo && usage === "interne")) return "Indique un destinataire ou un motif.";
  return null;
}

export const nombreZones = (f: Fichier) =>
  Object.values(f.zones).reduce((total, zones) => total + zones.length, 0);

/** `liste`, avec les zones de `source` pour les fichiers qu'elle connaît. */
export function reprendreZones(liste: Fichier[], source: Fichier[]): Fichier[] {
  const connues = new Map(source.map((f) => [f.id, f.zones]));
  return liste.map((f) => ({ ...f, zones: connues.get(f.id) ?? f.zones }));
}

/** `liste`, avec les pages gardées de `source` pour les fichiers qu'elle connaît. */
export function reprendrePages(liste: Fichier[], source: Fichier[]): Fichier[] {
  const connues = new Map(source.map((f) => [f.id, f.gardees]));
  return liste.map((f) => {
    const gardees = connues.get(f.id);
    // `null` est un choix : toutes les pages
    return gardees === undefined ? f : { ...f, gardees };
  });
}

/**
 * « 1-2, 5 » donne [0, 1, 4] : numéros dès 0, triés, sans doublon. Un texte vide garde toutes
 * les pages. `null` si la saisie est invalide.
 */
export function lirePages(texte: string, total: number): number[] | null {
  if (texte.trim() === "") return Array.from({ length: total }, (_, i) => i);
  const pages = new Set<number>();
  for (const partie of texte.split(",")) {
    const lue = /^\s*(\d+)\s*(?:-\s*(\d+)\s*)?$/.exec(partie);
    if (!lue) return null;
    const debut = Number(lue[1]);
    const fin = Number(lue[2] ?? lue[1]);
    // Avant de parcourir l'intervalle : il peut être immense
    if (debut < 1 || fin > total || debut > fin) return null;
    for (let n = debut; n <= fin; n++) pages.add(n - 1);
  }
  return [...pages].sort((a, b) => a - b);
}

/** L'inverse de `lirePages`, au propre : « 1-2, 5 ». */
export function ecrirePages(gardees: number[] | null, total: number): string {
  if (gardees === null) return total > 1 ? `1-${total}` : "1";
  const suites: [number, number][] = [];
  for (const page of gardees) {
    const derniere = suites[suites.length - 1];
    if (derniere && derniere[1] === page - 1) derniere[1] = page;
    else suites.push([page, page]);
  }
  return suites.map(([a, b]) => (a === b ? `${a + 1}` : `${a + 1}-${b + 1}`)).join(", ");
}

/**
 * Pages gardées après un clic sur « Garder cette page », ou `null` si la case ne doit rien faire :
 * il faut garder au moins une page, et une saisie à corriger ne s'annule pas en silence.
 */
export function basculer(f: Fichier, page: number, garder: boolean, aCorriger: boolean): number[] | null {
  if (aCorriger) return null;
  const gardees = f.gardees ?? Array.from({ length: f.pages }, (_, i) => i);
  const autres = gardees.filter((n) => n !== page);
  const pages = garder ? [...autres, page].sort((a, b) => a - b) : autres;
  return pages.length > 0 ? pages : null;
}

export function aidePages(total: number): string {
  const exemple = total >= 5 ? "1-2, 5" : total > 2 ? "1-2" : "1";
  return `Ce PDF a ${total} pages : écris par exemple ${exemple}.`;
}

export interface Point { x: number; y: number }
export interface Cadre { left: number; top: number; width: number; height: number }

/** En dessous, c'est un clic qui a bougé. En pixels à l'écran. */
const COTE_MINIMUM = 5;

/** Point de l'écran en parts de la page, ramené au bord s'il est dehors. */
export function situer(point: Point, cadre: Cadre): Point {
  const part = (valeur: number, debut: number, taille: number) =>
    Math.min(1, Math.max(0, (valeur - debut) / taille));
  return { x: part(point.x, cadre.left, cadre.width), y: part(point.y, cadre.top, cadre.height) };
}

/**
 * Zone entre `depart`, déjà situé sur la page, et un point de l'écran. `null` si elle est trop
 * petite. La page peut défiler entre les deux : un départ gardé en pixels glisserait avec elle.
 */
export function tracer(depart: Point, fin: Point, cadre: Cadre): Zone | null {
  const arrivee = situer(fin, cadre);
  const zone = {
    x0: Math.min(depart.x, arrivee.x), y0: Math.min(depart.y, arrivee.y),
    x1: Math.max(depart.x, arrivee.x), y1: Math.max(depart.y, arrivee.y),
  };
  const assez = (zone.x1 - zone.x0) * cadre.width >= COTE_MINIMUM
    && (zone.y1 - zone.y0) * cadre.height >= COTE_MINIMUM;
  return assez ? zone : null;
}

/** Envois l'un après l'autre, dans l'ordre. */
export class Envois {
  private suite: Promise<void> = Promise.resolve();
  private echec: { erreur: unknown } | null = null;

  ajouter(envoi: () => Promise<void>): void {
    this.suite = this.suite.then(envoi).catch((erreur: unknown) => {
      this.echec ??= { erreur };
    });
  }

  /** Attend la fin des envois, réussis ou non. */
  calmer(): Promise<void> {
    return this.suite;
  }

  /** Rejette si un envoi a échoué depuis le dernier appel. */
  async attendre(): Promise<void> {
    await this.suite;
    const echec = this.echec;
    this.echec = null;
    if (echec) throw echec.erreur;
  }
}

/** Envoie les pages gardées de chaque fichier. Seul le dernier choix d'un fichier compte. */
export class ChoixPages {
  private readonly derniers = new Map<number, symbol>();

  constructor(
    private readonly moteur: {
      definir(id: number, pages: number[]): Promise<unknown>;
      lister(): Promise<Fichier[]>;
    },
    private readonly ecran: {
      affiche(id: number): boolean;
      /** Le dernier choix est refusé. `gardees` : celui du moteur, `undefined` s'il ne répond pas. */
      retablir(id: number, gardees: number[] | null | undefined): void;
    },
  ) {}

  /** Note le choix comme le plus récent et rend son envoi, à lancer plus tard. */
  preparer(id: number, pages: number[]): () => Promise<void> {
    const envoi = Symbol();
    this.derniers.set(id, envoi);
    return async () => {
      try {
        await this.moteur.definir(id, pages);
      } catch (erreur) {
        const liste = await this.moteur.lister().catch(() => null);
        const connu = liste?.find((f) => f.id === id);
        // Fichier retiré entre-temps : plus rien à signaler
        if ((liste && !connu) || !this.ecran.affiche(id)) return;
        // Après l'attente : un choix plus récent a pu être fait
        if (this.derniers.get(id) === envoi) this.ecran.retablir(id, connu?.gardees);
        throw erreur;
      }
    };
  }

  oublier(id: number): void {
    this.derniers.delete(id);
  }
}

/** Un seul calcul à la fois ; seule la dernière demande est affichée. */
export class DernierSeulement<D, R> {
  private numero = 0;
  private actif = false;
  private attente: { demande: D } | null = null;

  constructor(
    private readonly lancer: (demande: D) => Promise<R>,
    private readonly afficher: (resultat: R) => void,
    private readonly signaler: (erreur: unknown) => void,
  ) {}

  demander(demande: D): void {
    this.numero++;
    this.attente = { demande };
    if (!this.actif) void this.continuer();
  }

  /** Abandonne tout ce qui est en cours ou en attente. */
  oublier(): void {
    this.numero++;
    this.attente = null;
  }

  private async continuer(): Promise<void> {
    this.actif = true;
    while (this.attente) {
      const { demande } = this.attente;
      const numero = this.numero;
      this.attente = null;
      try {
        const resultat = await this.lancer(demande);
        if (numero === this.numero) this.afficher(resultat);
      } catch (erreur) {
        if (numero === this.numero) this.signaler(erreur);
      }
    }
    this.actif = false;
  }
}

const accorder = (n: number, mot: string) => `${n} ${mot}${n > 1 ? "s" : ""}`;

export function resumer(b: Bilan, reunir: boolean): string {
  if (b.reuni !== null) return `${accorder(b.reussis, "fichier")} réunis dans ${b.reuni}.`;
  if (reunir) return `${b.annule ? "Annulé. " : ""}Aucun PDF créé.`;
  const parties = [
    b.reussis === 0 ? "Aucun fichier protégé" : `${accorder(b.reussis, "fichier")} protégé${b.reussis > 1 ? "s" : ""}`,
  ];
  if (b.echecs > 0) parties.push(accorder(b.echecs, "échec"));
  if (b.ignores > 0) parties.push(`${accorder(b.ignores, "photo")} ignorée${b.ignores > 1 ? "s" : ""}`);
  return `${b.annule ? "Annulé. " : ""}${parties.join(", ")}.`;
}

export function bilanRepetition(ignores: number): string {
  const s = ignores > 1 ? "s" : "";
  const laisses = `${ignores} fichier${s} laissé${s} de côté (page absente ou fichier non ouvert). `;
  return `${ignores > 0 ? laisses : ""}Vérifie chaque page avant d'envoyer.`;
}

/** Zooms proposés ; 1 montre la page entière. */
export const PALIERS = [1, 1.25, 1.5, 2, 3, 4];

export function prochainZoom(zoom: number, sens: 1 | -1): number {
  const suivants = sens === 1 ? PALIERS.filter((p) => p > zoom) : PALIERS.filter((p) => p < zoom).reverse();
  return suivants[0] ?? zoom;
}

export function nombreOuRien(texte: string): number | null {
  const propre = texte.trim().replace(",", ".");
  const nombre = Number(propre);
  return propre === "" || !Number.isFinite(nombre) ? null : nombre;
}

/** Date du jour au format du champ de saisie : « 2026-12-29 ». */
export function dateDuJour(jour = new Date()): string {
  const deux = (n: number) => String(n).padStart(2, "0");
  return `${jour.getFullYear()}-${deux(jour.getMonth() + 1)}-${deux(jour.getDate())}`;
}

/** « 2026-12-29 » donne « 29/12/2026 » ; une date effacée reste vide. */
export function dateAffichee(valeur: string): string {
  return valeur.split("-").reverse().join("/");
}
