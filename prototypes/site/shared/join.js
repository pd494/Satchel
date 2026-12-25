for (const form of document.querySelectorAll(".join")) {
  form.addEventListener("submit", (event) => {
    event.preventDefault()
    form.nextElementSibling.textContent = "This is a prototype. Your email was not sent or saved."
  })
}
