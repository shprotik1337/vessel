import "./preview.css";

/** Миниатюра афиши. Рисуется и тогда, когда включена другая тема. */
export function IndustrialPressPreview() {
  return (
    <div className="ip-preview" aria-hidden="true">
      <b>
        {Array.from("DAILY").map((letter) => (
          <span key={letter}>{letter}</span>
        ))}
      </b>
      <em>Edition</em>
      <i />
    </div>
  );
}
