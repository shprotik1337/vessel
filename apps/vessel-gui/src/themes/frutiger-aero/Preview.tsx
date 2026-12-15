import "./preview.css";

/** Миниатюра плеера на фоне неба. Рисуется и тогда, когда включена другая тема. */
export function FrutigerAeroPreview() {
  return (
    <div className="fa-preview" aria-hidden="true">
      <i />
      <i />
      <b>Frutiger Aero</b>
      <div className="fa-preview-bar">
        <span />
        <em />
        <span />
      </div>
    </div>
  );
}
