// La page affichée : zoom et déplacement. Tout ce qui touche à #cadre est ici.
import { PALIERS, prochainZoom } from "./etat";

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
}

const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E;

/** Marge autour de la page, comme dans style.css. */
const MARGE = 14;
/** Course de la molette qui vaut un palier. */
const CRAN = 60;

export function creerVue(actions: { surZoom(): void }): Vue {
  const cadre = $("cadre");
  const feuille = $("feuille");
  const image = $<HTMLImageElement>("page");
  const message = $("apercu-message");
  const plus = $<HTMLButtonElement>("zoom-plus");
  const moins = $<HTMLButtonElement>("zoom-moins");
  const valeur = $<HTMLButtonElement>("zoom-valeur");

  let zoom = 1;
  /** Page réellement visible, `null` sans image. */
  let visible: string | null = null;
  let adresse: string | null = null;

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
    valeur.textContent = `${Math.round(zoom * 100)} %`;
    valeur.disabled = visible === null || zoom === 1;
    moins.disabled = visible === null || zoom === PALIERS[0];
    plus.disabled = visible === null || zoom === PALIERS[PALIERS.length - 1];
  }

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

  let prise: { x: number; y: number; gauche: number; haut: number } | null = null;
  feuille.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    prise = { x: e.clientX, y: e.clientY, gauche: cadre.scrollLeft, haut: cadre.scrollTop };
    feuille.setPointerCapture(e.pointerId);
  });
  feuille.addEventListener("pointermove", (e) => {
    if (!prise) return;
    cadre.scrollLeft = prise.gauche + prise.x - e.clientX;
    cadre.scrollTop = prise.haut + prise.y - e.clientY;
  });
  // Émis à la fin de tout geste, même interrompu
  feuille.addEventListener("lostpointercapture", () => (prise = null));

  new ResizeObserver(dimensionner).observe(cadre);
  afficher();

  return {
    montrer(octets, cle) {
      oublierImage();
      const nouvelle = URL.createObjectURL(new Blob([octets], { type: "image/jpeg" }));
      adresse = nouvelle;
      image.onload = () => {
        if (adresse !== nouvelle) return;
        visible = cle;
        message.textContent = "";
        afficher();
        dimensionner();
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
      image.alt = texte;
    },
    zoom: () => zoom,
    remettreZoom() {
      zoom = 1;
      dimensionner();
      afficher();
    },
  };
}
