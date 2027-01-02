/// <reference types="vite/client" />
import { describe, expect, test, vi } from "vitest";
import {
  type Fichier, ChoixPages, DernierSeulement, Envois, aidePages, basculer, bilanRepetition, blocage, dateAffichee, dateDuJour, ecrirePages, lirePages,
  nombreOuRien, nombreZones, prochainZoom, reprendrePages, reprendreZones, resumer, reunionActive, situer, tracer,
} from "./etat";
import page from "../index.html?raw";

const fichier = (surcharge: Partial<Fichier> = {}): Fichier => ({
  id: 1, nom: "a.pdf", photo: false, pages: 1, etat: "pret", message: null, zones: {}, gardees: null, ...surcharge,
});
const saisie = { motif: "Location", destinataire: "", date: "29/12/2026", libre: "" };
const base = { fichiers: [fichier()], saisie, usage: "identite" as const, logo: false, reunir: false, pagesInvalides: null };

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
  const b = { reussis: 1, echecs: 0, ignores: 0, annule: false, reuni: null };
  expect(resumer(b, false)).toBe("1 fichier protégé.");
  expect(resumer({ ...b, reussis: 2, echecs: 1, ignores: 1 }, false)).toBe("2 fichiers protégés, 1 échec, 1 photo ignorée.");
  expect(resumer({ ...b, reussis: 0, echecs: 2 }, false)).toBe("Aucun fichier protégé, 2 échecs.");
  expect(resumer({ ...b, annule: true }, false)).toBe("Annulé. 1 fichier protégé.");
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

const zone = { x0: 0.1, y0: 0.1, x1: 0.5, y1: 0.5 };

describe("tracé d'une zone", () => {
  const cadre = { left: 100, top: 50, width: 200, height: 400 };
  const verifier = (obtenue: ReturnType<typeof tracer>, attendue: typeof zone) => {
    for (const cote of ["x0", "y0", "x1", "y1"] as const) expect(obtenue![cote]).toBeCloseTo(attendue[cote]);
  };
  test("dans les deux sens", () => {
    verifier(tracer(situer({ x: 120, y: 90 }, cadre), { x: 200, y: 250 }, cadre), zone);
    verifier(tracer(situer({ x: 200, y: 250 }, cadre), { x: 120, y: 90 }, cadre), zone);
  });
  test("relâché hors de la page", () => {
    verifier(tracer(situer({ x: 120, y: 90 }, cadre), { x: 999, y: 999 }, cadre), { ...zone, x1: 1, y1: 1 });
  });
  test("trop petit pour être voulu", () => {
    expect(tracer(situer({ x: 120, y: 90 }, cadre), { x: 123, y: 200 }, cadre)).toBeNull();
  });
  test("le début reste sur la donnée si la page défile ou s'agrandit pendant le tracé", () => {
    const depart = situer({ x: 120, y: 90 }, cadre);
    verifier(tracer(depart, { x: 200, y: 100 }, { ...cadre, top: -100 }), zone);
    verifier(tracer(depart, { x: 300, y: 450 }, { ...cadre, width: 400, height: 800 }), zone);
  });
});

test("compte les zones de toutes les pages", () => {
  expect(nombreZones(fichier({ zones: { 0: [zone, zone], 3: [zone] } }))).toBe(3);
});

test("« Autre PDF » est bloqué tant qu'il reste des zones", () => {
  const fichiers = [fichier({ photo: true, zones: { 0: [zone] } }), fichier()];
  expect(blocage({ ...base, fichiers, usage: "interne" })).toMatch(/zones masquées/);
  expect(blocage({ ...base, fichiers })).toBeNull();
});

describe("envois des zones", () => {
  test("l'un après l'autre", async () => {
    const journal: string[] = [];
    const envois = new Envois();
    for (const nom of ["a", "b"]) {
      envois.ajouter(async () => {
        journal.push(`${nom} part`);
        await new Promise((ok) => setTimeout(ok, 5));
        journal.push(`${nom} arrive`);
      });
    }
    await envois.attendre();
    expect(journal).toEqual(["a part", "a arrive", "b part", "b arrive"]);
  });
  test("un échec est signalé une fois et n'arrête pas les suivants", async () => {
    const envois = new Envois();
    const suivant = vi.fn(async () => {});
    envois.ajouter(() => Promise.reject(new Error("refus")));
    envois.ajouter(suivant);
    await expect(envois.attendre()).rejects.toThrow("refus");
    expect(suivant).toHaveBeenCalledOnce();
    await expect(envois.attendre()).resolves.toBeUndefined();
  });
});

test("après une répétition, demande de vérifier et compte les fichiers laissés de côté", () => {
  expect(bilanRepetition(0)).toBe("Vérifie chaque page avant d'envoyer.");
  expect(bilanRepetition(1)).toBe(
    "1 fichier laissé de côté (page absente ou fichier non ouvert). Vérifie chaque page avant d'envoyer.",
  );
  expect(bilanRepetition(2)).toBe(
    "2 fichiers laissés de côté (page absente ou fichier non ouvert). Vérifie chaque page avant d'envoyer.",
  );
});

test("une liste en retard ne change pas les zones affichées", () => {
  const affiches = [fichier({ id: 1 }), fichier({ id: 2, zones: { 0: [zone] } })];
  // Partie du moteur avant que la zone de 1 soit retirée et celle de 2 tracée
  const retard = [fichier({ id: 1, zones: { 0: [zone] } }), fichier({ id: 2 }), fichier({ id: 3, zones: { 1: [zone] } })];
  expect(reprendreZones(retard, affiches).map((f) => f.zones)).toEqual([{}, { 0: [zone] }, { 1: [zone] }]);
});

describe("réunir en un seul PDF", () => {
  const deux = [fichier({ id: 1 }), fichier({ id: 2, nom: "c.pdf" })];
  test("seulement si coché, pour une pièce d'identité et plusieurs fichiers", () => {
    expect(reunionActive(true, "identite", deux)).toBe(true);
    expect(reunionActive(false, "identite", deux)).toBe(false);
    expect(reunionActive(true, "interne", deux)).toBe(false);
    expect(reunionActive(true, "identite", deux.slice(1))).toBe(false);
  });
  test("bloqué tant qu'un fichier manquerait au dossier", () => {
    const avec = (etat: Fichier["etat"], reunir: boolean) =>
      blocage({ ...base, fichiers: [deux[0]!, { ...deux[1]!, etat }], reunir });
    expect(avec("mot_de_passe", true)).toBe("Saisis le mot de passe de c.pdf, ou retire-le.");
    expect(avec("erreur", true)).toBe("Retire c.pdf : il est illisible.");
    expect(avec("pret", true)).toBeNull();
    expect(avec("mot_de_passe", false)).toBeNull();
    expect(avec("erreur", false)).toBeNull();
  });
  test("résume la réunion", () => {
    const b = { reussis: 0, echecs: 0, ignores: 0, annule: false, reuni: null };
    expect(resumer({ ...b, reussis: 3, reuni: "dossier_filigrane.pdf" }, true)).toBe(
      "3 fichiers réunis dans dossier_filigrane.pdf.",
    );
    expect(resumer({ ...b, echecs: 1 }, true)).toBe("Aucun PDF créé.");
    expect(resumer({ ...b, annule: true }, true)).toBe("Annulé. Aucun PDF créé.");
  });
});

describe("pages à garder", () => {
  test.each([
    ["1-2, 5", [0, 1, 4]], ["5, 1,2", [0, 1, 4]], [" 2 - 3 ", [1, 2]], ["1,1,1-2", [0, 1]],
    ["", [0, 1, 2, 3, 4, 5]], ["6", [5]],
    ["0", null], ["9", null], ["3-1", null], ["1-9", null], ["a", null], ["1,,2", null], ["1-", null], ["1.5", null],
    ["1-999999999999", null],
  ])("lire « %s » sur 6 pages", (texte, attendu) => expect(lirePages(texte, 6)).toEqual(attendu));

  test("les numéros se rangent comme des nombres", () => {
    expect(lirePages("10, 9, 2", 12)).toEqual([1, 8, 9]);
  });
  test("écrire les pages", () => {
    expect(ecrirePages([0, 1, 4], 6)).toBe("1-2, 5");
    expect(ecrirePages([0, 2, 4], 6)).toBe("1, 3, 5");
    expect(ecrirePages(null, 6)).toBe("1-6");
  });
  test("aide", () => {
    expect(aidePages(6)).toBe("Ce PDF a 6 pages : écris par exemple 1-2, 5.");
    expect(aidePages(3)).toBe("Ce PDF a 3 pages : écris par exemple 1-2.");
    expect(aidePages(2)).toBe("Ce PDF a 2 pages : écris par exemple 1.");
  });
  test("la case retire ou remet une page", () => {
    const f = fichier({ pages: 3 });
    expect(basculer(f, 1, false, false)).toEqual([0, 2]);
    expect(basculer({ ...f, gardees: [2] }, 0, true, false)).toEqual([0, 2]);
  });
  test("la case ne retire pas la dernière page gardée", () => {
    expect(basculer(fichier({ pages: 3, gardees: [1] }), 1, false, false)).toBeNull();
  });
  test("la case n'agit pas tant que la saisie est à corriger", () => {
    const f = fichier({ pages: 6 });
    // « 1-2, 9 » est affiché : l'ancien choix, sans la page 3, ne doit pas s'appliquer
    expect(basculer(f, 2, false, true)).toBeNull();
    expect(basculer({ ...f, gardees: [0, 1] }, 2, true, true)).toBeNull();
  });
  test("une saisie invalide bloque Protéger", () => {
    expect(blocage({ ...base, pagesInvalides: "avis.pdf" })).toBe("Corrige les pages à garder de avis.pdf.");
  });
  test("une liste reçue garde le choix affiché", () => {
    const liste = [fichier({ pages: 3 }), fichier({ id: 2, pages: 3 })];
    const recue = reprendrePages(liste, [fichier({ pages: 3, gardees: [1] })]);
    expect(recue.map((f) => f.gardees)).toEqual([[1], null]);
  });
  test("une liste en retard ne remet pas un choix annulé", () => {
    const recue = reprendrePages([fichier({ pages: 3, gardees: [1] })], [fichier({ pages: 3 })]);
    expect(recue[0]!.gardees).toBeNull();
  });
});

describe("envoi des pages gardées", () => {
  const panne = () => Promise.reject(new Error("panne"));
  /** `definir` répond à chaque appel dans l'ordre ; `retablis` note ce que l'écran doit reprendre. */
  const essayer = (definir: (() => Promise<unknown>)[], lister: () => Promise<Fichier[]>, affiche = true) => {
    const retablis: unknown[] = [];
    const choix = new ChoixPages(
      { definir: () => definir.shift()!(), lister },
      { affiche: () => affiche, retablir: (id, gardees) => retablis.push([id, gardees]) });
    return { choix, retablis };
  };
  const moteur = async () => [fichier({ pages: 3, gardees: [1] })];

  test("un choix accepté ne change rien à l'écran", async () => {
    const { choix, retablis } = essayer([async () => {}], moteur);
    await choix.preparer(1, [0])();
    expect(retablis).toEqual([]);
  });
  test("un refus rend le choix du moteur et reste signalé", async () => {
    const { choix, retablis } = essayer([panne], moteur);
    await expect(choix.preparer(1, [0])()).rejects.toThrow("panne");
    expect(retablis).toEqual([[1, [1]]]);
  });
  test("sans réponse du moteur, le choix est inconnu", async () => {
    const { choix, retablis } = essayer([panne], panne);
    await expect(choix.preparer(1, [0])()).rejects.toThrow("panne");
    expect(retablis).toEqual([[1, undefined]]);
  });
  test("un choix plus récent l'emporte, même fait pendant la relecture", async () => {
    for (const lister of [moteur, panne]) {
      const { choix, retablis } = essayer([panne, async () => {}], async () => {
        suivant = choix.preparer(1, [2]);
        return lister();
      });
      let suivant = async () => {};
      await expect(choix.preparer(1, [0])()).rejects.toThrow("panne");
      await suivant();
      expect(retablis).toEqual([]);
    }
  });
  test("un fichier retiré entre-temps ne signale rien", async () => {
    // Le moteur ne le connaît plus, mais l'écran l'affiche encore
    const parti = essayer([panne], async () => []);
    await expect(parti.choix.preparer(1, [0])()).resolves.toBeUndefined();
    // L'écran l'a déjà oublié et le moteur ne répond pas
    const oublie = essayer([panne], panne, false);
    await expect(oublie.choix.preparer(1, [0])()).resolves.toBeUndefined();
    expect([...parti.retablis, ...oublie.retablis]).toEqual([]);
  });
});
