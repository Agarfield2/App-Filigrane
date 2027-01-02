// La page affichée : zoom, déplacement et tracé des zones. Tout ce qui touche à #cadre est ici.
import { type Point, type Zone, PALIERS, prochainZoom, situer, tracer } from "./etat";

export interface Vue {
  /** `cle` identifie le fichier et la page de l'image : « id:page ». */
  montrer(octets: ArrayBuffer, cle: string): void;
  /** Retire l'image et affiche un message à la place. */
  vider(message: string): void;
  /** Affiche un message si la page `cle` n'est pas encore visible, sans retirer l'image. */
  attendre(message: string, cle: string): void;
  decrire(texte: string): void;
  zoom(): number;
  remettreZoom(): void;
  /**
   * Zones de la page `cle`. Rien ne s'affiche ni ne se trace tant qu'une autre page est
   * visible : la zone tomberait sur une page que la personne ne voit pas.
   */
  zones(liste: Zone[], cle: string, modifiable: boolean): void;
  masquage(actif: boolean): void;
  /** Grise la page `cle` si elle est retirée du résultat. Sans effet sur une autre page visible. */
  retiree(oui: boolean, cle: string): void;
}

const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E;

/** Marge autour de la page, comme dans style.css. */
const MARGE = 14;
/** Course de la molette qui vaut un palier. */
const CRAN = 60;

export function creerVue(actions: { surZoom(): void; surZones(zones: Zone[]): void }): Vue {
  const cadre = $("cadre");
  const feuille = $("feuille");
  const image = $<HTMLImageElement>("page");
  const message = $("apercu-message");
  const plus = $<HTMLButtonElement>("zoom-plus");
  const moins = $<HTMLButtonElement>("zoom-moins");
  const valeur = $<HTMLButtonElement>("zoom-valeur");
  const calque = $("calque");
  const masquer = $<HTMLButtonElement>("masquer");

  let zoom = 1;
  /** Page réellement visible, `null` sans image. */
  let visible: string | null = null;
  let adresse: string | null = null;

  /** Page à griser, `null` si la page choisie est gardée. */
  let cleRetiree: string | null = null;
  let description = "";

  let enMasquage = false;
  let liste: Zone[] = [];
  /** Page à laquelle appartient `liste`. */
  let cleZones: string | null = null;
  let modifiable = false;
  /** Vrai tant que l'image du moteur ne contient pas encore les derniers rectangles. */
  let opaque = false;
  /** Nombre de changements de zones, pour reconnaître une image partie avant le dernier. */
  let tracees = 0;
  /** Début du tracé, en parts de la page. */
  let depart: Point | null = null;
  /** Dernière position de la souris pendant le tracé, à l'écran. */
  let pointe: Point = { x: 0, y: 0 };
  const ebauche = document.createElement("div");
  ebauche.className = "opaque";

  function dimensionner(): void {
    if (visible === null) return;
    const rapport = image.naturalWidth / image.naturalHeight;
    const largeur = cadre.offsetWidth - 2 * MARGE;
    const hauteur = cadre.offsetHeight - 2 * MARGE;
    const entiere = Math.max(1, Math.floor(Math.min(largeur, hauteur * rapport)));
    feuille.style.width = `${entiere * zoom}px`;
    feuille.style.height = `${(entiere * zoom) / rapport}px`;
  }

  function afficher(): void {
    feuille.hidden = visible === null;
    const grisee = visible !== null && visible === cleRetiree;
    feuille.classList.toggle("retiree", grisee);
    $("page-retiree").hidden = !grisee;
    image.alt = grisee ? `${description}, page retirée` : description;
    valeur.textContent = `${Math.round(zoom * 100)} %`;
    valeur.disabled = visible === null || zoom === 1;
    moins.disabled = visible === null || zoom === PALIERS[0];
    plus.disabled = visible === null || zoom === PALIERS[PALIERS.length - 1];
  }

  function placer(bloc: HTMLElement, zone: Zone): void {
    bloc.style.left = `${zone.x0 * 100}%`;
    bloc.style.top = `${zone.y0 * 100}%`;
    bloc.style.width = `${(zone.x1 - zone.x0) * 100}%`;
    bloc.style.height = `${(zone.y1 - zone.y0) * 100}%`;
  }

  function dessinerZones(): void {
    const blocs = visible !== null && visible === cleZones ? liste.map((zone, i) => {
      const bloc = document.createElement("div");
      bloc.classList.toggle("opaque", opaque);
      placer(bloc, zone);
      if (modifiable) {
        const retirer = document.createElement("button");
        retirer.type = "button";
        retirer.textContent = "✕";
        retirer.setAttribute("aria-label", `Retirer la zone ${i + 1}`);
        retirer.addEventListener("click", () => {
          masquer.focus();
          changer(liste.filter((_, j) => j !== i));
        });
        bloc.append(retirer);
      }
      return bloc;
    }) : [];
    calque.replaceChildren(...blocs);
    // Un aperçu peut arriver pendant un tracé
    if (depart) ebaucher();
  }

  function changer(zones: Zone[]): void {
    liste = zones;
    opaque = true;
    tracees++;
    dessinerZones();
    actions.surZones(zones);
  }

  const zoneTracee = () => depart && tracer(depart, pointe, feuille.getBoundingClientRect());

  function ebaucher(): void {
    const zone = zoneTracee();
    if (zone) {
      placer(ebauche, zone);
      calque.append(ebauche);
    } else {
      ebauche.remove();
    }
  }

  function abandonner(): void {
    depart = null;
    ebauche.remove();
  }

  function basculer(actif: boolean): void {
    enMasquage = actif;
    abandonner();
    masquer.setAttribute("aria-pressed", String(actif));
    cadre.classList.toggle("masquage", actif);
  }

  masquer.addEventListener("click", () => basculer(!enMasquage));
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && enMasquage) basculer(false);
  });

  function oublierImage(): void {
    if (adresse) URL.revokeObjectURL(adresse);
    adresse = null;
  }

  /** Change le zoom en gardant sous (x, y) le même point de la page. */
  function zoomer(nouveau: number, x?: number, y?: number): void {
    if (nouveau === zoom || visible === null) return;
    const bords = cadre.getBoundingClientRect();
    const px = x ?? bords.left + bords.width / 2;
    const py = y ?? bords.top + bords.height / 2;
    const avant = feuille.getBoundingClientRect();
    const partX = (px - avant.left) / avant.width;
    const partY = (py - avant.top) / avant.height;
    zoom = nouveau;
    dimensionner();
    const apres = feuille.getBoundingClientRect();
    cadre.scrollLeft += apres.left + partX * apres.width - px;
    cadre.scrollTop += apres.top + partY * apres.height - py;
    if (depart) ebaucher();
    afficher();
    actions.surZoom();
  }

  plus.addEventListener("click", () => zoomer(prochainZoom(zoom, 1)));
  moins.addEventListener("click", () => zoomer(prochainZoom(zoom, -1)));
  valeur.addEventListener("click", () => zoomer(1));

  let course = 0;
  cadre.addEventListener("wheel", (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    // Un pavé tactile envoie beaucoup de petits mouvements
    course = Math.sign(course) === Math.sign(e.deltaY) ? course + e.deltaY : e.deltaY;
    if (Math.abs(course) < CRAN) return;
    zoomer(prochainZoom(zoom, course < 0 ? 1 : -1), e.clientX, e.clientY);
    course = 0;
  }, { passive: false });

  // La page bouge sous une souris immobile : la zone change quand même
  cadre.addEventListener("scroll", () => {
    if (depart) ebaucher();
  });

  let prise: { x: number; y: number; gauche: number; haut: number } | null = null;
  feuille.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    if (enMasquage) {
      if (!modifiable || visible !== cleZones) return;
      pointe = { x: e.clientX, y: e.clientY };
      depart = situer(pointe, feuille.getBoundingClientRect());
      feuille.setPointerCapture(e.pointerId);
      return;
    }
    prise = { x: e.clientX, y: e.clientY, gauche: cadre.scrollLeft, haut: cadre.scrollTop };
    feuille.setPointerCapture(e.pointerId);
  });
  feuille.addEventListener("pointermove", (e) => {
    if (depart) {
      pointe = { x: e.clientX, y: e.clientY };
      ebaucher();
      return;
    }
    if (!prise) return;
    cadre.scrollLeft = prise.gauche + prise.x - e.clientX;
    cadre.scrollTop = prise.haut + prise.y - e.clientY;
  });
  // Émis à la fin de tout geste, même interrompu
  feuille.addEventListener("lostpointercapture", () => {
    prise = null;
    abandonner();
  });
  feuille.addEventListener("pointerup", (e) => {
    if (!depart) return;
    pointe = { x: e.clientX, y: e.clientY };
    const zone = zoneTracee();
    abandonner();
    if (zone) changer([...liste, zone]);
  });

  new ResizeObserver(dimensionner).observe(cadre);
  afficher();

  return {
    montrer(octets, cle) {
      oublierImage();
      const connues = tracees;
      const nouvelle = URL.createObjectURL(new Blob([octets], { type: "image/jpeg" }));
      adresse = nouvelle;
      image.onload = () => {
        if (adresse !== nouvelle) return;
        visible = cle;
        message.textContent = "";
        if (connues === tracees) opaque = false;
        afficher();
        dimensionner();
        dessinerZones();
      };
      image.src = nouvelle;
    },
    vider(texte) {
      oublierImage();
      image.removeAttribute("src");
      visible = null;
      message.textContent = texte;
      afficher();
    },
    attendre(texte, cle) {
      if (visible !== cle) message.textContent = texte;
    },
    decrire(texte) {
      description = texte;
      afficher();
    },
    zones(nouvelles, cle, permis) {
      // Page changée ou traitement lancé pendant un tracé : il n'a plus de sens
      if (cle !== cleZones || !permis) abandonner();
      [liste, cleZones, modifiable] = [nouvelles, cle, permis];
      masquer.disabled = !permis;
      dessinerZones();
    },
    masquage: basculer,
    retiree(oui, cle) {
      cleRetiree = oui ? cle : null;
      afficher();
    },
    zoom: () => zoom,
    remettreZoom() {
      zoom = 1;
      dimensionner();
      afficher();
    },
  };
}
