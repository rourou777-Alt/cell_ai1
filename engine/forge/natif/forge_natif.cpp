// Accélérateurs natifs de Forge (C++17).
// - forge_resumer_erreurs : condense la sortie de rustc/cargo (erreurs uniques, sans avertissements)
//   pour que le prompt de correction reste court et ciblé.
// - forge_similarite : similarité de Jaccard entre les mots-clés de deux textes.
// Interface C pure : aucune exception ne traverse la frontière FFI.

#include <algorithm>
#include <cctype>
#include <cstddef>
#include <cstring>
#include <string>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace {

constexpr std::size_t kLignesMaxParBloc = 14;
constexpr std::size_t kLongueurMinMot = 4;

bool commence_par(std::string_view s, std::string_view p) {
    return s.size() >= p.size() && s.compare(0, p.size(), p) == 0;
}

// Clé de dédoublonnage : première ligne sans chiffres (les numéros de ligne changent d'un tour à l'autre).
std::string cle_bloc(std::string_view premiere) {
    std::string cle;
    cle.reserve(premiere.size());
    for (char c : premiere) {
        if (!std::isdigit(static_cast<unsigned char>(c))) cle.push_back(c);
    }
    return cle;
}

std::vector<std::string_view> lignes(std::string_view texte) {
    std::vector<std::string_view> resultat;
    std::size_t debut = 0;
    while (debut <= texte.size()) {
        std::size_t fin = texte.find('\n', debut);
        if (fin == std::string_view::npos) fin = texte.size();
        std::string_view l = texte.substr(debut, fin - debut);
        if (!l.empty() && l.back() == '\r') l.remove_suffix(1);
        resultat.push_back(l);
        if (fin == texte.size()) break;
        debut = fin + 1;
    }
    return resultat;
}

bool debut_erreur(std::string_view l) {
    return commence_par(l, "error[") || commence_par(l, "error:");
}

bool debut_autre_bloc(std::string_view l) {
    return commence_par(l, "warning") || commence_par(l, "note:") || commence_par(l, "help:") ||
           commence_par(l, "For more information") || commence_par(l, "Some errors") ||
           commence_par(l, "   Compiling") || commence_par(l, "    Checking") ||
           commence_par(l, "    Finished") || commence_par(l, "    Blocking");
}

std::unordered_set<std::string> mots(std::string_view texte) {
    std::unordered_set<std::string> ensemble;
    std::string courant;
    auto valider = [&]() {
        // Compte les caractères UTF-8 (octets de tête uniquement), comme la version Rust.
        std::size_t n = 0;
        for (unsigned char c : courant) n += (c & 0xC0) != 0x80;
        if (n >= kLongueurMinMot) ensemble.insert(courant);
        courant.clear();
    };
    for (unsigned char c : texte) {
        if (c >= 0x80 || std::isalnum(c)) {
            courant.push_back(c < 0x80 ? static_cast<char>(std::tolower(c)) : static_cast<char>(c));
        } else {
            valider();
        }
    }
    valider();
    return ensemble;
}

}  // namespace

extern "C" {

// Écrit le résumé dans `sortie` (au plus `capacite` octets, sans zéro final).
// Renvoie la taille complète du résumé : si elle dépasse `capacite`, rappeler avec plus de place.
std::size_t forge_resumer_erreurs(const char* entree, std::size_t longueur, char* sortie,
                                  std::size_t capacite, std::size_t max_blocs) {
    if (entree == nullptr) return 0;
    std::string resume;
    try {
        auto toutes = lignes(std::string_view(entree, longueur));
        std::unordered_set<std::string> vues;
        std::size_t blocs = 0;
        for (std::size_t i = 0; i < toutes.size() && blocs < max_blocs; ++i) {
            if (!debut_erreur(toutes[i])) continue;
            // Ignore la ligne récapitulative « error: could not compile ».
            if (commence_par(toutes[i], "error: could not compile") ||
                commence_par(toutes[i], "error: aborting")) continue;
            if (!vues.insert(cle_bloc(toutes[i])).second) continue;
            std::size_t pris = 0;
            for (std::size_t j = i; j < toutes.size() && pris < kLignesMaxParBloc; ++j, ++pris) {
                if (j > i && (debut_erreur(toutes[j]) || debut_autre_bloc(toutes[j]))) break;
                resume.append(toutes[j]);
                resume.push_back('\n');
            }
            resume.push_back('\n');
            ++blocs;
        }
        if (blocs == 0) {
            // Pas d'erreur rustc reconnue (panique, Godot...) : renvoie la fin du journal.
            std::size_t debut = toutes.size() > 40 ? toutes.size() - 40 : 0;
            for (std::size_t i = debut; i < toutes.size(); ++i) {
                resume.append(toutes[i]);
                resume.push_back('\n');
            }
        }
    } catch (...) {
        return 0;
    }
    while (!resume.empty() && (resume.back() == '\n' || resume.back() == ' ')) resume.pop_back();
    if (sortie != nullptr) std::memcpy(sortie, resume.data(), std::min(capacite, resume.size()));
    return resume.size();
}

double forge_similarite(const char* a, std::size_t la, const char* b, std::size_t lb) {
    try {
        auto ma = mots(std::string_view(a ? a : "", a ? la : 0));
        auto mb = mots(std::string_view(b ? b : "", b ? lb : 0));
        std::size_t communs = 0;
        for (const auto& m : ma) communs += mb.count(m);
        std::size_t union_ = ma.size() + mb.size() - communs;
        return union_ == 0 ? 0.0 : static_cast<double>(communs) / static_cast<double>(union_);
    } catch (...) {
        return 0.0;
    }
}

}  // extern "C"
