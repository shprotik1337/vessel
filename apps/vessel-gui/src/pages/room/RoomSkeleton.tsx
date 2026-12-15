import anim from "../RoomTransitions.module.css";

export function RoomSkeleton() {
  return (
    <div className={`view ${anim.roomSkelPage}`} aria-busy="true">
      <div className={anim.roomSkelTopbar}>
        <div className={anim.roomSkelTopLeft}>
          <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 84, height: 32 }} />
          <div className={anim.roomSkelHeading}>
            <div className={anim.skel} style={{ width: 170, height: 24 }} />
            <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 130, height: 18 }} />
          </div>
        </div>
        <div className={anim.roomSkelTopRight}>
          <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 108, height: 32 }} />
          <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: 78, height: 32 }} />
        </div>
      </div>

      <div className={anim.roomSkelSplit}>
        <div className={anim.roomSkelMain}>
          <div className={anim.roomSkelHero}>
            <div className={`${anim.skel} ${anim.roomSkelArt}`} />
            <div className={anim.roomSkelMeta}>
              <div className={anim.skel} style={{ width: "62%", height: 28 }} />
              <div className={anim.skel} style={{ width: "36%", height: 18 }} />
              <div className={anim.skel} style={{ width: "100%", height: 6, marginTop: 10 }} />
              <div className={anim.roomSkelControls}>
                <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
                <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 46, height: 46 }} />
                <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 28, height: 28 }} />
              </div>
            </div>
          </div>

          <div className={anim.roomSkelCard}>
            <div className={anim.skel} style={{ width: 180, height: 18 }} />
            <div className={`${anim.skel} ${anim.skelPill}`} style={{ width: "100%", height: 38 }} />
          </div>

          <div className={anim.roomSkelCard}>
            <div className={anim.skel} style={{ width: 200, height: 18 }} />
            {[0, 1, 2, 3].map((i) => (
              <div key={i} className={anim.roomSkelRow}>
                <div className={anim.skel} style={{ width: 44, height: 44, flexShrink: 0 }} />
                <div className={anim.roomSkelRowMeta}>
                  <div className={anim.skel} style={{ width: `${55 - i * 6}%`, height: 14 }} />
                  <div className={anim.skel} style={{ width: `${32 - i * 3}%`, height: 12 }} />
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className={anim.roomSkelCard}>
          <div className={anim.skel} style={{ width: 140, height: 18 }} />
          {[0, 1, 2].map((i) => (
            <div key={i} className={anim.roomSkelRow}>
              <div className={`${anim.skel} ${anim.skelCircle}`} style={{ width: 36, height: 36 }} />
              <div className={anim.roomSkelRowMeta}>
                <div className={anim.skel} style={{ width: "68%", height: 14 }} />
                <div className={anim.skel} style={{ width: "44%", height: 11 }} />
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
