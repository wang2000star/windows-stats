const preview = document.querySelector("#preview");
const photo = preview.querySelector("img");
const caption = document.querySelector("figcaption");
const choices = [...document.querySelectorAll(".choices a")];
const modal = document.querySelector("dialog");
const large = modal.querySelector("img");

function choose(link) {
  for (const item of choices) item.setAttribute("aria-current", String(item === link));
  preview.href = photo.src = link.href;
  photo.alt = caption.textContent = link.dataset.caption;
}
for (const link of choices) {
  link.addEventListener("click", event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    choose(link);
  });
  link.addEventListener("keydown", event => {
    if (!["ArrowRight", "ArrowLeft"].includes(event.key)) return;
    event.preventDefault();
    const step = event.key === "ArrowRight" ? 1 : -1;
    const next = choices[(choices.indexOf(link) + choices.length + step) % choices.length];
    choose(next);
    next.focus();
  });
}
if (modal.showModal) {
  preview.addEventListener("click", event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    large.src = photo.src;
    large.alt = photo.alt;
    modal.showModal();
  });
  modal.addEventListener("click", event => {
    if (event.target === modal || event.target === large) modal.close();
  });
}
