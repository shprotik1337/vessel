import { useSession } from "../../../store";
import { Themes } from "../../Themes";
import styles from "./ThemesSection.module.css";

/** Премиальные темы; базовый режим и палитра остаются во «Внешнем виде». */
export function ThemesSection() {
  const { lang } = useSession();
  const ru = lang === "ru";

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">{ru ? "Темы" : "Themes"}</h1>
        <p className="sett-page-sub">
          {ru ? "Готовые оформления для всего приложения." : "Ready-made looks for the whole app."}
        </p>
      </div>
      <div className={styles.themes}>
        <Themes embedded />
      </div>
    </div>
  );
}
