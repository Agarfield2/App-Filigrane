// Règles de l'interface, sans accès à la page : testées dans etat.test.ts.

export type Usage = "identite" | "interne";

export interface Fichier {
  id: number;
  nom: string;
  photo: boolean;
  pages: number;
  etat: "pret" | "mot_de_passe" | "erreur";
  message: string | null;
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
}

interface Situation {
  fichiers: Fichier[];
  saisie: Saisie;
  usage: Usage;
  logo: boolean;
}

/** Explique ce qui manque pour protéger, ou `null` si tout est prêt. */
export function blocage({ fichiers, saisie, usage, logo }: Situation): string | null {
  if (fichiers.length === 0) return "Ajoute un fichier pour commencer.";
  const compatibles = fichiers.filter((f) => usage === "identite" || !f.photo);
  if (compatibles.length === 0) return "« Autre PDF » n'accepte que les PDF.";
  if (!compatibles.some((f) => f.etat === "pret")) {
    return compatibles.some((f) => f.etat === "mot_de_passe")
      ? "Saisis le mot de passe du PDF."
      : "Aucun fichier utilisable dans la liste.";
  }
  const texte = [saisie.motif, saisie.destinataire, saisie.libre].some((t) => t.trim() !== "");
  if (!texte && !(logo && usage === "interne")) return "Indique un destinataire ou un motif.";
  return null;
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

export function resumer(b: Bilan): string {
  const parties = [
    b.reussis === 0 ? "Aucun fichier protégé" : `${accorder(b.reussis, "fichier")} protégé${b.reussis > 1 ? "s" : ""}`,
  ];
  if (b.echecs > 0) parties.push(accorder(b.echecs, "échec"));
  if (b.ignores > 0) parties.push(`${accorder(b.ignores, "photo")} ignorée${b.ignores > 1 ? "s" : ""}`);
  return `${b.annule ? "Annulé. " : ""}${parties.join(", ")}.`;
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
