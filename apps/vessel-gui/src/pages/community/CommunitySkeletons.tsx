import anim from "../RoomTransitions.module.css";

export function CommunityRoomsSkeleton() {
  return (
    <div className={anim.commRoomSkelStrip} aria-busy="true">
      {[0, 1].map((i) => (
        <div key={i} className={anim.commRoomSkelCard}>
          <div className={anim.commRoomSkelAvatars}>
            <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
            <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
          </div>
          <div className={anim.skel} style={{ width: `${68 - i * 14}%`, height: 16 }} />
          <div className={anim.skel} style={{ width: "52%", height: 12 }} />
        </div>
      ))}
    </div>
  );
}

export function CommunityListenersSkeleton() {
  return (
    <div className={anim.commListenerSkelList} aria-busy="true">
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <div key={i} className={anim.commListenerSkelRow}>
          <div className={anim.skel} style={{ width: 16, height: 14, flexShrink: 0 }} />
          <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 34, height: 34 }} />
          <div className={anim.roomSkelRowMeta}>
            <div className={anim.skel} style={{ width: `${54 - i * 4}%`, height: 14 }} />
            <div className={anim.skel} style={{ width: `${36 - i * 2}%`, height: 11 }} />
          </div>
          <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 42, height: 22, flexShrink: 0 }} />
        </div>
      ))}
    </div>
  );
}
