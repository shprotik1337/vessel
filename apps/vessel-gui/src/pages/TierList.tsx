import anim from "./RoomTransitions.module.css";
import { TierListView } from "./community/tierlist/TierListView";

export function TierList() {
  return (
    <div className={`view comm-page ${anim.commPageIn}`}>
      <TierListView />
    </div>
  );
}
