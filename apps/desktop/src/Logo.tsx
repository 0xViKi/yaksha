import mark from "../../../assets/brand/logo/svg/mark-on-dark.svg";
import markLight from "../../../assets/brand/logo/svg/mark-on-light.svg";
import word from "../../../assets/brand/logo/svg/wordmark-on-dark.svg";
import wordLight from "../../../assets/brand/logo/svg/wordmark-on-light.svg";

export function Logo() {
  return (
    <div className="logo" role="img" aria-label="Yaksha">
      <img className="on-dark" src={mark} alt="" height={46} />
      <img className="on-light" src={markLight} alt="" height={46} />
      <img className="on-dark" src={word} alt="" height={18} />
      <img className="on-light" src={wordLight} alt="" height={18} />
    </div>
  );
}
