# Shamata 0.18 — Richting & Verkenning voor Gemini Carbon

Dit document zet de visie en kwaliteitscriteria neer voor **Shamata 0.18**, met **Shamata 0.17** als huidige baseline. Het is nadrukkelijk geen dichtgetimmerd stappenplan: de bedoeling is dat jij (Gemini Carbon) de `0.17`-codebase in deze projectmap verkent, mogelijkheden blootlegt en dit document verder uiteenzet en uitbreidt met concrete technische voorstellen, ideeën en een testaanpak.

---

## 1. De kernvisie voor 0.18

Shamata is ontworpen om te spelen en te analyseren als een menselijke top-grootmeester — denk aan de manier waarop **Peter Svidler** in de studio naar een stelling kijkt. Dat vraagt om drie samenhangende kwaliteiten:

1. **Menselijke top-GM zetkeuze**
   * Voorkeur voor logische, planmatige en praktisch speelbare zetten (structuur, initiatief, stukactiviteit, risicobeheersing) boven onbegrijpelijke "computer-lijnen" die alleen werken onder foutloos tegenspel.
   * Sterk in kritieke beslismomenten waar een menselijke speler druk houdt, vereenvoudigt of juist complicaties zoekt op basis van de stelling.

2. **Zuivere, goed gekalibreerde evaluatie**
   * Een score moet de werkelijke praktische en strategische balans van de stelling weerspiegelen — geen wilde centipawn-sprongen door losse heuristieken of overschatte compensatie.
   * Rustige stellingen blijven realistisch dicht bij evenwicht; dynamisch initiatief, koningsveiligheid en eindspelkenmerken wegen evenwichtig mee.
   * Ook de tweede en derde kandidaatzet (`MultiPV`) moeten hout snijden en zinvolle menselijke alternatieven laten zien.

3. **De juiste diepte voor het type stelling**
   * Diep en scherp rekenen waar concrete tactiek, offers of eindspelprecisie dat vereisen.
   * Rust en stabiliteit in strategische fases, zonder dat de evaluatie per extra ply onrustig heen en weer schiet.

---

## 2. Wat we willen kunnen toetsen ten opzichte van 0.17

Wanneer we straks ideeën uitproberen, willen we kunnen zien of een kandidaat-versie echt dichter bij dit ideaal komt dan de `0.17`-baseline:

* **Move matching & karakter op GM-partijen:** Hoe verhoudt Shamata zich tot zetten van top-grootmeesters (top-1 en top-3), en waar kiest Shamata bewust een menselijker plan dan een pure brute-force engine?
* **Evaluatie-zuiverheid & stabiliteit:** Blijft het scoreverloop over oplopende dieptes (bijv. diepte 8 → 12 → 16 → 20) rustig en verklaarbaar, en klopt het eindspel- en dynamiekgevoel?
* **Diepte zonder schijnwinst:** Als een kandidaat dieper of anders zoekt, levert dat dan echt zuiverder beslissingen op, of wordt tactiek gemist door te agressieve pruning/reducties?

---

## 3. Jouw opdracht: Uiteenzetten en uitbreiden

Gebruik je toegang tot de huidige `0.17`-codebase en eventuele bestaande test-tools in deze projectmap om dit plan vorm te geven:

* **Analyseer eerst de huidige staat van 0.17:** Hoe zijn evaluatie, search, pruning/extensions en analyse-instellingen nu opgebouwd? Waar zitten de grootste kansen om het menselijke GM-karakter en de evaluatiezuiverheid te versterken?
* **Zet concrete richtingen en ideeën uiteen:** Welke aanpassingen in evaluatie, search-gedrag of analyse-logica zie jij als meest kansrijk voor `0.18`? Geef daarbij gerust meerdere opties en benoem de afwegingen (tradeoffs) tussen menselijkheid, tactische scherpte en rekendiepte.
* **Breid dit plan uit met een test- en meetopzet:** Stel voor hoe we in deze repo een goede benchmark- en regressieset kunnen opbouwen (bijv. met top-GM-partijen, Svidler-achtige studio-stellingen en theoretische eindspelen) waarmee elke kandidaat eerlijk naast `0.17` gelegd kan worden.
* **Houd ruimte voor dialoog:** Presenteer je uitgewerkte plan en eerste bevindingen eerst als voorstel zodat we samen kunnen kiezen welke richtingen we uitwerken en testen.