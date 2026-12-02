export type ItemKind = "image" | "video" | "note" | "link";

export interface PeggedItem {
  id: string;
  kind: ItemKind;
  path: string;
  thumbPath: string | null;
  title: string;
  previewText: string | null;
  url: string | null;
  tilt: number;
  pinned: boolean;
  held: boolean;
  fromInbox: boolean;
  width: number;
  height: number;
  createdAt: number;
}

export interface AppSettings {
  active: boolean;
  toggleShortcut: string;
  searchShortcut: string;
  hangCopiedImages: boolean;
  hangCopiedText: boolean;
  hangCopiedLinks: boolean;
  maxLooseItems: number;
  zoomOnHover: boolean;
  soundOn: boolean;
  hideInFullscreen: boolean;
  watchScreenshots: boolean;
  customWatchFolders: string[];
}

export interface HitRect {
  x: number;
  y: number;
  width: number;
  height: number;
}
