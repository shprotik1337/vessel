import { useEffect, useState } from "react";

const REPO = "shprotik1337/vessel";
export const REPO_URL = `https://github.com/${REPO}`;
const LATEST_URL = `${REPO_URL}/releases/latest`;

export type BuildId = "setup" | "portable" | "appimage" | "deb" | "rpm";

export interface Build {
  url: string;
  sizeMb: number | null;
}

export interface Release {
  version: string | null;
  builds: Record<BuildId, Build>;
}

const MATCH: Record<BuildId, RegExp> = {
  setup: /setup\.exe$/i,
  portable: /^vessel\.exe$/i,
  appimage: /\.AppImage$/i,
  deb: /\.deb$/i,
  rpm: /\.rpm$/i,
};

const ids = Object.keys(MATCH) as BuildId[];
/** Пока GitHub не ответил (или не ответил вовсе), кнопки ведут на страницу релиза. */
const FALLBACK: Release = {
  version: null,
  builds: Object.fromEntries(ids.map((id) => [id, { url: LATEST_URL, sizeMb: null }])) as Release["builds"],
};

/** Последний релиз берётся с GitHub, поэтому ссылки не устаревают с новой версией. */
export function useRelease(): Release {
  const [release, setRelease] = useState(FALLBACK);
  useEffect(() => {
    const abort = new AbortController();
    fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { signal: abort.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((data: { tag_name: string; assets: { name: string; size: number; browser_download_url: string }[] }) => {
        const builds = { ...FALLBACK.builds };
        for (const id of ids) {
          const file = data.assets.find((a) => MATCH[id].test(a.name));
          if (file?.browser_download_url.startsWith(`${REPO_URL}/`)) {
            builds[id] = { url: file.browser_download_url, sizeMb: Math.round(file.size / 1e6) };
          }
        }
        setRelease({ version: data.tag_name.replace(/^v/, ""), builds });
      })
      .catch(() => {});
    return () => abort.abort();
  }, []);
  return release;
}

export const isLinux = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
