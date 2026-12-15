import { ConfirmModal, TextInputModal } from "../../components/Modal";
import { PlaylistCoverModal } from "../../components/PlaylistCoverModal";
import { t } from "../../i18n";
import type { Playlist } from "../../api/types";

export interface LibraryDeleteTarget {
  id: string;
  title: string;
  isAlbum: boolean;
}

interface LibraryModalsProps {
  lang: "ru" | "en";
  renameTarget: Playlist | null;
  descTarget: Playlist | null;
  coverTarget: Playlist | null;
  deleteTarget: LibraryDeleteTarget | null;
  onRename: (nextTitle: string) => void;
  onCloseRename: () => void;
  onEditDescription: (nextDesc: string) => void;
  onCloseDescription: () => void;
  onChangeCover: (coverUrl: string | null) => void;
  onCloseCover: () => void;
  onDelete: () => void;
  onCloseDelete: () => void;
}

export function LibraryModals({
  lang,
  renameTarget,
  descTarget,
  coverTarget,
  deleteTarget,
  onRename,
  onCloseRename,
  onEditDescription,
  onCloseDescription,
  onChangeCover,
  onCloseCover,
  onDelete,
  onCloseDelete,
}: LibraryModalsProps) {
  return (
    <>
      {renameTarget && (
        <TextInputModal
          lang={lang}
          title={t(lang, "playlist.renamePrompt")}
          initial={renameTarget.title}
          confirmText={t(lang, "common.rename")}
          onSubmit={onRename}
          onClose={onCloseRename}
        />
      )}

      {descTarget && (
        <TextInputModal
          lang={lang}
          title={lang === "ru" ? "Описание плейлиста" : "Playlist description"}
          hint={lang === "ru" ? "Оставьте пустым, чтобы убрать описание" : "Leave empty to clear description"}
          placeholder={lang === "ru" ? "Например: вечерний чилл…" : "E.g. late night chill…"}
          initial={descTarget.description ?? ""}
          confirmText={t(lang, "common.save")}
          onSubmit={onEditDescription}
          onClose={onCloseDescription}
        />
      )}

      {coverTarget && (
        <PlaylistCoverModal
          lang={lang}
          playlistTitle={coverTarget.title}
          tracks={coverTarget.tracks}
          initialUrl={coverTarget.cover_url}
          onSave={onChangeCover}
          onClose={onCloseCover}
        />
      )}

      {deleteTarget && (
        <ConfirmModal
          lang={lang}
          title={
            deleteTarget.isAlbum
              ? lang === "ru"
                ? "Удалить альбом?"
                : "Remove album?"
              : lang === "ru"
                ? "Удалить плейлист?"
                : "Delete playlist?"
          }
          text={
            deleteTarget.isAlbum
              ? lang === "ru"
                ? `Удалить альбом «${deleteTarget.title}» из библиотеки?`
                : `Remove album "${deleteTarget.title}" from library?`
              : lang === "ru"
                ? `Удалить плейлист «${deleteTarget.title}»?`
                : `Delete playlist "${deleteTarget.title}"?`
          }
          confirmText={t(lang, "common.delete")}
          onConfirm={onDelete}
          onClose={onCloseDelete}
        />
      )}
    </>
  );
}
