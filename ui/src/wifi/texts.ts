// The page's own two dictionaries (spec 101, R5.2): French for a browser in `fr*`, else English.
// Its own small file, not the application's, so that the page's bundle stays small.
// No middle dot and no em dash in what the page shows.

const en = {
  title: "Connect your Solite to Wi-Fi",
  boxName: "Box name",
  only24: "Only 2.4 GHz networks are shown",
  closesIn: "This hotspot closes in {time}",
  networks: "Wi-Fi networks",
  refresh: "Refresh",
  refreshHint: "Your phone may disconnect for a moment",
  scanning: "Scanning...",
  none: "No network found yet",
  other: "Other network",
  otherName: "Network name",
  password: "Password",
  show: "Show password",
  hide: "Hide password",
  openNetwork: "Open network, no password",
  warning: "This hotspot is open: set the box up at home, it closes by itself",
  connect: "Connect",
  change: "Choose another network",
  joining: "Connecting to {ssid}...",
  reconnecting: "Reconnecting to {hotspot}...",
  joined: "Connected. Your Solite is at {url} (name {name})",
  openSolite: "Open Solite",
  next: "Rejoin your home Wi-Fi on this phone, then open the link. Create your account within {min} min of plugging the box in",
  unplug: "If the box asks to unplug it, do so and open the link again",
  notSaved:
    "Joined, but the box could not keep the settings: it will need them again after a power cut",
  wrongPassword: "Wrong password",
  notFound: "Network not found: is it in range and on 2.4 GHz?",
  noAddress: "No address from the network",
  failed: "Could not connect",
  invalidPassword: "The password has 8 to 63 characters, or 64 hexadecimal digits",
  closed:
    "The hotspot is closed. If you chose a network, the box has probably joined it: look for {name} in your router's list of devices, or try {url}. Otherwise unplug the box and plug it back in",
  minutes: "{n} min",
  seconds: "{n} s",
};

export type TextKey = keyof typeof en;

const fr: Record<TextKey, string> = {
  title: "Connectez votre Solite au Wi-Fi",
  boxName: "Nom du boîtier",
  only24: "Seuls les réseaux 2,4 GHz sont affichés",
  closesIn: "Ce point d'accès se ferme dans {time}",
  networks: "Réseaux Wi-Fi",
  refresh: "Actualiser",
  refreshHint: "Votre téléphone peut se déconnecter un instant",
  scanning: "Recherche...",
  none: "Aucun réseau trouvé pour l'instant",
  other: "Autre réseau",
  otherName: "Nom du réseau",
  password: "Mot de passe",
  show: "Afficher le mot de passe",
  hide: "Masquer le mot de passe",
  openNetwork: "Réseau ouvert, sans mot de passe",
  warning: "Ce point d'accès est ouvert : configurez le boîtier chez vous, il se ferme tout seul",
  connect: "Se connecter",
  change: "Choisir un autre réseau",
  joining: "Connexion à {ssid}...",
  reconnecting: "Reconnexion à {hotspot}...",
  joined: "Connecté. Votre Solite est à {url} (nom {name})",
  openSolite: "Ouvrir Solite",
  next: "Reconnectez ce téléphone à votre Wi-Fi, puis ouvrez le lien. Créez votre compte dans les {min} min qui suivent le branchement du boîtier",
  unplug: "Si le boîtier demande de le débrancher, faites-le et ouvrez de nouveau le lien",
  notSaved:
    "Connecté, mais le boîtier n'a pas pu garder les réglages : il en aura de nouveau besoin après une coupure de courant",
  wrongPassword: "Mot de passe incorrect",
  notFound: "Réseau introuvable : est-il à portée et en 2,4 GHz ?",
  noAddress: "Le réseau n'a pas donné d'adresse",
  failed: "Connexion impossible",
  invalidPassword: "Le mot de passe fait de 8 à 63 caractères, ou 64 chiffres hexadécimaux",
  closed:
    "Le point d'accès est fermé. Si vous avez choisi un réseau, le boîtier l'a probablement rejoint : cherchez {name} dans la liste des appareils de votre routeur, ou essayez {url}. Sinon débranchez le boîtier et rebranchez-le",
  minutes: "{n} min",
  seconds: "{n} s",
};

export const dictionaries = { en, fr } as const;
export type Language = keyof typeof dictionaries;

/** `fr*` gives French, anything else English. */
export function pickLanguage(browserLanguage: string | undefined): Language {
  return browserLanguage?.toLowerCase().startsWith("fr") ? "fr" : "en";
}

/** The text of a key with its `{name}` holes filled. */
export function text(
  language: Language,
  key: TextKey,
  values: Record<string, string | number> = {},
): string {
  return dictionaries[language][key].replace(/\{(\w+)\}/g, (_, name: string) =>
    String(values[name] ?? ""),
  );
}
