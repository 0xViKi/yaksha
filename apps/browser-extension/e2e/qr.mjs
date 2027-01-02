// A QR code as websites draw it.
/** otpauth://totp/Tidewater:mara?secret=GEZDGNBVGY3TQOJQ&issuer=Tidewater, one number for each row. */
const CODE = "1fde8e87f 10435f841 174aa5d5d 1746d395d 17479885d 104a41641 1fd55557f 1994400 1b49e2741 63424afe ac9317d7 1f2039126 17c2b063 102d7a78e 1664a65f4 1411333dd d5fb66d9 4822947b 3cda6a7d 189ac24e7 4f352108 1d2d60632 1553283db 16096f2af 1e663b3f8 1ea271a 1fc867758 104c10714 1757ba7fb 175c06580 174ff3b11 1058a244f 1fdc53358".split(" ");
export const QR = `<svg id="qr" width="200" height="200" viewBox="-4 -4 41 41" style="background:#fff" shape-rendering="crispEdges"><path d="${CODE.flatMap((row, y) => [...parseInt(row, 16).toString(2).padStart(33, "0")].map((dot, x) => dot === "1" ? `M${x} ${y}h1v1h-1z` : "")).join("")}"/></svg>`;
