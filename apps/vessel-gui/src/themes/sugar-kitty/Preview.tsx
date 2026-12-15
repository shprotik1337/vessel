import "./preview.css";

/** Миниатюра главной. Рисуется и тогда, когда включена другая тема. */
export function SugarKittyPreview() {
  return (
    <div className="sk-preview" aria-hidden="true">
      <i className="sk-preview-glaze" />
      <i className="sk-preview-neon" />
      <i className="sk-preview-kitty" />
      <i className="sk-preview-berry" />
      <i className="sk-preview-cupcake" />
      <span>Sugar Kitty</span>
    </div>
  );
}
