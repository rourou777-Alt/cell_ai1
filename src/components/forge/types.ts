export interface GenerationOptions {
  description: string;
  sortie: string;
  modele: string;
  web: boolean;
  lancer: boolean;
  validerAvecGodot: boolean;
  sortieGodot: string;
  godotBin: string;
  memoire: string;
}

export interface GenerationResult {
  success: boolean;
  output: string;
  error: string;
  duration: number;
}

export interface DiagnosticResult {
  success: boolean;
  diagnostic: string;
  error: string;
}

export interface MemoireStats {
  jeuxGeneres: number;
  jeuxReussis: number;
  correctionsAcceptees: number;
  correctionsRefusees: number;
  reparationsAutomatiques: number;
  recherchesWeb: number;
  mediasTelecharges: number;
  dureeTotaleSecondes: number;
  leconsCount: number;
  historiqueMedias: MediaHistoryEntry[];
}

export interface MediaHistoryEntry {
  descriptionJeu: string;
  imageUrl: string;
  audioUrl: string;
  date: string;
}

export const defaultOptions: GenerationOptions = {
  description: "",
  sortie: "template_bevy",
  modele: "",
  web: false,
  lancer: false,
  validerAvecGodot: false,
  sortieGodot: "jeu_godot",
  godotBin: "",
  memoire: ".forge",
};
