/// <reference types="vite/client" />
import { describe, expect, test, vi } from "vitest";
import { type Fichier, DernierSeulement, blocage, dateAffichee, dateDuJour, nombreOuRien, prochainZoom, resumer } from "./etat";
import page from "../index.html?raw";

const fichier = (surcharge: Partial<Fichier> = {}): Fichier => ({
  id: 1, nom: "a.pdf", photo: false, pages: 1, etat: "pret", message: null, ...surcharge,
});
const saisie = { motif: "Location", destinataire: "", date: "29/12/2026", libre: "" };
const base = { fichiers: [fichier()], saisie, usage: "identite" as const, logo: false };

describe("blocage du bouton Protéger", () => {
  test("rien à signaler quand tout est prêt", () => {
    expect(blocage(base)).toBeNull();
    expect(blocage({ ...base, saisie: { ...saisie, motif: "", libre: "Copie" } })).toBeNull();
  });
  test("sans fichier", () => {
    expect(blocage({ ...base, fichiers: [] })).toMatch(/fichier/);
  });
  test("sans texte", () => {
    const vide = { ...saisie, motif: "  " };
    expect(blocage({ ...base, saisie: vide })).toMatch(/destinataire/);
    expect(blocage({ ...base, saisie: vide, usage: "interne", logo: true })).toBeNull();
    expect(blocage({ ...base, saisie: vide, usage: "identite", logo: true })).not.toBeNull();
  });
  test("fichier verrouillé ou inutilisable", () => {
    expect(blocage({ ...base, fichiers: [fichier({ etat: "mot_de_passe" })] })).toMatch(/mot de passe/);
    expect(blocage({ ...base, fichiers: [fichier({ etat: "erreur" })] })).toMatch(/utilisable/);
    expect(blocage({ ...base, fichiers: [fichier(), fichier({ etat: "erreur" })] })).toBeNull();
  });
  test("seulement des photos en « Autre PDF »", () => {
    const photo = fichier({ photo: true });
    expect(blocage({ ...base, usage: "interne", fichiers: [photo] })).toMatch(/PDF/);
    expect(blocage({ ...base, usage: "interne", fichiers: [photo, fichier()] })).toBeNull();
  });
});

test("un aperçu périmé ne remplace pas un plus récent", async () => {
  const attentes: ((v: string) => void)[] = [];
  const recus: string[] = [];
  const lancer = vi.fn((_: number) => new Promise<string>((ok) => attentes.push(ok)));
  const file = new DernierSeulement(lancer, (v) => recus.push(v), () => {});
  file.demander(1);
  file.demander(2);
  file.demander(3);
  expect(lancer).toHaveBeenCalledTimes(1); // un seul calcul à la fois
  attentes[0]!("un");
  await vi.waitFor(() => expect(lancer).toHaveBeenCalledTimes(2));
  expect(lancer).toHaveBeenLastCalledWith(3); // la demande 2 est abandonnée
  attentes[1]!("trois");
  await vi.waitFor(() => expect(recus).toEqual(["trois"]));
});

test("une demande annulée ne s'affiche pas", async () => {
  let finir!: (v: string) => void;
  const recus: string[] = [];
  const file = new DernierSeulement(() => new Promise<string>((ok) => (finir = ok)), (v) => recus.push(v), () => {});
  file.demander(1);
  file.oublier();
  finir("un");
  await new Promise((r) => setTimeout(r));
  expect(recus).toEqual([]);
});

test("une erreur n'empêche pas la suite", async () => {
  const recus: unknown[] = [];
  const file = new DernierSeulement(
    async (n: number) => { if (n === 1) throw "échec"; return n; },
    (v) => recus.push(v), (e) => recus.push(e));
  file.demander(1);
  await vi.waitFor(() => expect(recus).toEqual(["échec"]));
  file.demander(2);
  await vi.waitFor(() => expect(recus).toEqual(["échec", 2]));
});

test("résume le traitement", () => {
  const b = { reussis: 1, echecs: 0, ignores: 0, annule: false };
  expect(resumer(b)).toBe("1 fichier protégé.");
  expect(resumer({ ...b, reussis: 2, echecs: 1, ignores: 1 })).toBe("2 fichiers protégés, 1 échec, 1 photo ignorée.");
  expect(resumer({ ...b, reussis: 0, echecs: 2 })).toBe("Aucun fichier protégé, 2 échecs.");
  expect(resumer({ ...b, annule: true })).toBe("Annulé. 1 fichier protégé.");
});

test("lit les nombres à la française", () => {
  expect(nombreOuRien("")).toBeNull();
  expect(nombreOuRien("0,5")).toBe(0.5);
  expect(nombreOuRien("-30")).toBe(-30);
  expect(nombreOuRien("abc")).toBeNull();
  expect(dateDuJour(new Date(2026, 11, 9))).toBe("2026-12-09");
  expect(dateAffichee("2026-12-09")).toBe("09/12/2026");
  expect(dateAffichee("")).toBe("");
});

test("le navigateur ne bloque jamais « Protéger » en silence", () => {
  // Un champ refusé dans les options repliées rendait le bouton muet
  expect(page).toMatch(/<form id="formulaire"[^>]*\snovalidate/);
});

test("le zoom avance par paliers, sans dépasser", () => {
  expect(prochainZoom(1, 1)).toBe(1.25);
  expect(prochainZoom(4, 1)).toBe(4);
  expect(prochainZoom(1, -1)).toBe(1);
  expect(prochainZoom(1.5, -1)).toBe(1.25);
});
