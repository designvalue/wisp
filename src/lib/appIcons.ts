import { useEffect, useState } from "react";
import { ipc } from "../services/ipc";

let cache: Promise<Record<string, string>> | null = null;

/** The call apps' own icons (from the apps on this computer), as image URLs by app key. */
export function loadCallAppIcons(): Promise<Record<string, string>> {
  cache ??= ipc
    .callAppIcons()
    .then((all) =>
      Object.fromEntries(
        // data: URLs, which the app's content policy allows for images (blob: isn't).
        Object.entries(all).map(([key, bytes]) => [key, `data:image/png;base64,${btoa(String.fromCharCode(...bytes))}`]),
      ),
    )
    .catch(() => {
      cache = null;
      return {};
    });
  return cache;
}

export function useCallAppIcons(): Record<string, string> {
  const [icons, setIcons] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    loadCallAppIcons().then((i) => live && setIcons(i));
    return () => {
      live = false;
    };
  }, []);
  return icons;
}
