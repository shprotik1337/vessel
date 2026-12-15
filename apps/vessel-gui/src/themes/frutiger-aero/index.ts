import type { ThemeSlots } from "../types";
import { ArtistHead } from "./slots/ArtistHead";
import { ChartEntryNote, ChartsStatus } from "./slots/Charts";
import { EditionHead } from "./slots/EditionHead";
import { EqualizerHead, EqualizerPanel, EqualizerScale } from "./slots/Equalizer";
import { LibraryEntry, LibraryRecord, LibrarySummary } from "./slots/Library";
import { LyricsHead } from "./slots/LyricsHead";
import { PlayerSignal } from "./slots/PlayerSignal";
import { RoomBill, RoomTicket } from "./slots/Room";
import { RecentlyPlayed, SearchCount } from "./slots/Search";
import { Welcome } from "./slots/Welcome";

export const FRUTIGER_AERO_SLOTS: ThemeSlots = {
  "home.masthead": Welcome,
  "charts.masthead": ChartsStatus,
  "charts.entry": ChartEntryNote,
  "search.count": SearchCount,
  "search.recent": RecentlyPlayed,
  "library.summary": LibrarySummary,
  "library.entry": LibraryEntry,
  "library.record": LibraryRecord,
  "edition.head": EditionHead,
  "artist.head": ArtistHead,
  "player.signal": PlayerSignal,
  "lyrics.head": LyricsHead,
  "room.bill": RoomBill,
  "room.ticket": RoomTicket,
  "equalizer.head": EqualizerHead,
  "equalizer.panel": EqualizerPanel,
  "equalizer.scale": EqualizerScale,
};
