import "./preview.css";

/** Миниатюра главной. Рисуется и тогда, когда включена другая тема, поэтому без холста. */
export function DigitalRainPreview() {
  return (
    <div className="dr-preview" aria-hidden="true">
      <i className="dr-preview-rain" />
      <i className="dr-preview-rain dr-preview-rain-near" />
      <i className="dr-preview-guide" />
      <span>Digital Rain</span>
    </div>
  );
}
