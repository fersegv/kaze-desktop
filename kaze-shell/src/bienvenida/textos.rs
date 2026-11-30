//! Los textos de la Bienvenida en cada idioma. Al elegir idioma y pulsar
//! "Siguiente", el resto de la Bienvenida sale en ese idioma (el resto de Kaze,
//! de momento, va en español).
//!
//! Cada texto tiene sus 9 versiones, siempre en este orden:
//! español, català, euskara, galego, English, français, Deutsch, italiano, português.
//! Donde pone `{}` va algo (un nombre, un número…): se rellena con [`tf`].

use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lengua {
    Es,
    Ca,
    Eu,
    Gl,
    En,
    Fr,
    De,
    It,
    Pt,
}

impl Lengua {
    /// La lengua de un código de idioma ("ca_ES" → català).
    pub fn de_idioma(codigo: &str) -> Lengua {
        match codigo.split('_').next().unwrap_or("") {
            "ca" => Lengua::Ca,
            "eu" => Lengua::Eu,
            "gl" => Lengua::Gl,
            "en" => Lengua::En,
            "fr" => Lengua::Fr,
            "de" => Lengua::De,
            "it" => Lengua::It,
            "pt" => Lengua::Pt,
            _ => Lengua::Es,
        }
    }
}

thread_local! {
    static LENGUA: Cell<Lengua> = const { Cell::new(Lengua::Es) };
}

pub fn poner(lengua: Lengua) {
    LENGUA.with(|l| l.set(lengua));
}

pub fn actual() -> Lengua {
    LENGUA.with(|l| l.get())
}

/// Un texto en la lengua de ahora.
pub fn t(clave: T) -> &'static str {
    tabla(clave)[actual() as usize]
}

/// Un texto con huecos `{}` rellenados en orden.
pub fn tf(clave: T, valores: &[&str]) -> String {
    let mut texto = t(clave).to_string();
    for valor in valores {
        texto = texto.replacen("{}", valor, 1);
    }
    texto
}

macro_rules! textos {
    ($($clave:ident => [$es:expr, $ca:expr, $eu:expr, $gl:expr, $en:expr, $fr:expr, $de:expr, $it:expr, $pt:expr $(,)?]),* $(,)?) => {
        /// Cada texto de la Bienvenida.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[allow(clippy::enum_variant_names)]
        pub enum T { $($clave),* }

        fn tabla(clave: T) -> [&'static str; 9] {
            match clave { $(T::$clave => [$es, $ca, $eu, $gl, $en, $fr, $de, $it, $pt]),* }
        }

        #[cfg(test)]
        const TODAS: &[T] = &[$(T::$clave),*];
    };
}

textos! {
    // ───── Los pasos ─────
    PasoDe => ["Paso {} de {} · {}", "Pas {} de {} · {}", "{}/{} urratsa · {}", "Paso {} de {} · {}", "Step {} of {} · {}", "Étape {} sur {} · {}", "Schritt {} von {} · {}", "Passo {} di {} · {}", "Passo {} de {} · {}"],
    NIdioma => ["Idioma", "Idioma", "Hizkuntza", "Idioma", "Language", "Langue", "Sprache", "Lingua", "Idioma"],
    NRegion => ["Región", "Regió", "Eskualdea", "Rexión", "Region", "Région", "Region", "Regione", "Região"],
    NTeclado => ["Teclado", "Teclat", "Teklatua", "Teclado", "Keyboard", "Clavier", "Tastatur", "Tastiera", "Teclado"],
    NRed => ["Red", "Xarxa", "Sarea", "Rede", "Network", "Réseau", "Netzwerk", "Rete", "Rede"],
    NCuenta => ["Cuenta", "Compte", "Kontua", "Conta", "Account", "Compte", "Konto", "Account", "Conta"],
    NPrivacidad => ["Privacidad", "Privadesa", "Pribatutasuna", "Privacidade", "Privacy", "Confidentialité", "Datenschutz", "Privacy", "Privacidade"],
    NPersonaliza => ["Personaliza", "Personalitza", "Pertsonalizatu", "Personaliza", "Personalize", "Personnaliser", "Anpassen", "Personalizza", "Personalizar"],
    NEscritorio => ["Escritorio", "Escriptori", "Mahaigaina", "Escritorio", "Desktop", "Bureau", "Desktop", "Desktop", "Ambiente de trabalho"],
    NApps => ["Apps", "Apps", "Aplikazioak", "Apps", "Apps", "Applis", "Apps", "App", "Apps"],
    NListo => ["Listo", "Llest", "Prest", "Listo", "Done", "Terminé", "Fertig", "Fatto", "Pronto"],

    TIdioma => ["¿En qué idioma?", "En quina llengua?", "Zein hizkuntzatan?", "En que idioma?", "Which language?", "Quelle langue ?", "Welche Sprache?", "Quale lingua?", "Em que idioma?"],
    TRegion => ["¿Dónde estás?", "On ets?", "Non zaude?", "Onde estás?", "Where are you?", "Où êtes-vous ?", "Wo bist du?", "Dove ti trovi?", "Onde estás?"],
    TTeclado => ["¿Cómo es tu teclado?", "Com és el teu teclat?", "Nolakoa da zure teklatua?", "Como é o teu teclado?", "What's your keyboard like?", "Quel est votre clavier ?", "Wie ist deine Tastatur?", "Com'è la tua tastiera?", "Como é o teu teclado?"],
    TRed => ["Conéctate a Internet", "Connecta't a Internet", "Konektatu Internetera", "Conéctate a Internet", "Get online", "Connectez-vous à Internet", "Mit dem Internet verbinden", "Connettiti a Internet", "Liga-te à Internet"],
    TCuenta => ["¿Quién va a usar este equipo?", "Qui farà servir aquest equip?", "Nork erabiliko du ekipo hau?", "Quen vai usar este equipo?", "Who's going to use this PC?", "Qui va utiliser cet ordinateur ?", "Wer benutzt diesen PC?", "Chi userà questo PC?", "Quem vai usar este computador?"],
    TPrivacidad => ["Tu privacidad", "La teva privadesa", "Zure pribatutasuna", "A túa privacidade", "Your privacy", "Votre confidentialité", "Deine Privatsphäre", "La tua privacy", "A tua privacidade"],
    TPersonaliza => ["Hazlo tuyo", "Fes-lo teu", "Egizu zurea", "Faino teu", "Make it yours", "Faites-le vôtre", "Mach es zu deinem", "Rendilo tuo", "Torna-o teu"],
    TEscritorio => ["Tu escritorio", "El teu escriptori", "Zure mahaigaina", "O teu escritorio", "Your desktop", "Votre bureau", "Dein Desktop", "Il tuo desktop", "O teu ambiente de trabalho"],
    TApps => ["Tus apps", "Les teves apps", "Zure aplikazioak", "As túas apps", "Your apps", "Vos applis", "Deine Apps", "Le tue app", "As tuas apps"],
    TResumen => ["Todo listo para empezar", "Tot a punt per començar", "Dena prest hasteko", "Todo listo para comezar", "All set to start", "Tout est prêt", "Alles bereit", "Tutto pronto per iniziare", "Tudo pronto para começar"],

    XIdioma => [
        "La Bienvenida y las apps (Chrome, LibreOffice…) usarán este idioma. El resto de Kaze, de momento, habla español.",
        "La Benvinguda i les apps (Chrome, LibreOffice…) faran servir aquesta llengua. La resta de Kaze, de moment, parla castellà.",
        "Ongietorriak eta aplikazioek (Chrome, LibreOffice…) hizkuntza hau erabiliko dute. Kazeren gainerakoa, oraingoz, gaztelaniaz dago.",
        "A Benvida e as apps (Chrome, LibreOffice…) usarán este idioma. O resto de Kaze, polo de agora, fala castelán.",
        "This welcome and your apps (Chrome, LibreOffice…) will use this language. The rest of Kaze speaks Spanish for now.",
        "Cet accueil et vos applis (Chrome, LibreOffice…) utiliseront cette langue. Le reste de Kaze parle espagnol pour l'instant.",
        "Diese Begrüßung und deine Apps (Chrome, LibreOffice…) verwenden diese Sprache. Der Rest von Kaze spricht vorerst Spanisch.",
        "Questo benvenuto e le app (Chrome, LibreOffice…) useranno questa lingua. Il resto di Kaze, per ora, parla spagnolo.",
        "Esta boas-vindas e as apps (Chrome, LibreOffice…) vão usar este idioma. O resto do Kaze, por agora, fala espanhol.",
    ],
    XRegion => [
        "Para poner bien la hora, la fecha, los números y la moneda.",
        "Per posar bé l'hora, la data, els números i la moneda.",
        "Ordua, data, zenbakiak eta moneta ondo jartzeko.",
        "Para poñer ben a hora, a data, os números e a moeda.",
        "To get the time, date, numbers and currency right.",
        "Pour régler l'heure, la date, les nombres et la monnaie.",
        "Damit Uhrzeit, Datum, Zahlen und Währung stimmen.",
        "Per impostare bene ora, data, numeri e valuta.",
        "Para acertar a hora, a data, os números e a moeda.",
    ],
    XTeclado => [
        "Elige el tuyo y pruébalo escribiendo. Si dudas, fíjate en dónde está la @ o si tiene ñ.",
        "Tria el teu i prova'l escrivint. Si dubtes, fixa't on és l'@ o si té ñ.",
        "Aukeratu zurea eta probatu idatziz. Zalantzarik baduzu, begiratu non dagoen @ edo ñ duen.",
        "Escolle o teu e próbao escribindo. Se dubidas, fíxate onde está a @ ou se ten ñ.",
        "Pick yours and try it by typing. Not sure? Check where the @ is.",
        "Choisissez le vôtre et essayez-le en tapant. En cas de doute, regardez où est le @.",
        "Wähle deine und probiere sie aus. Unsicher? Schau, wo das @ ist.",
        "Scegli la tua e provala scrivendo. Se hai dubbi, guarda dov'è la @.",
        "Escolhe o teu e experimenta a escrever. Na dúvida, vê onde está o @.",
    ],
    XRed => [
        "Para instalar apps y recibir las actualizaciones de Kaze OS. También puedes hacerlo luego.",
        "Per instal·lar apps i rebre les actualitzacions de Kaze OS. També ho pots fer després.",
        "Aplikazioak instalatzeko eta Kaze OSen eguneraketak jasotzeko. Gero ere egin dezakezu.",
        "Para instalar apps e recibir as actualizacións de Kaze OS. Tamén podes facelo despois.",
        "To install apps and get Kaze OS updates. You can also do it later.",
        "Pour installer des applis et recevoir les mises à jour de Kaze OS. Vous pouvez aussi le faire plus tard.",
        "Um Apps zu installieren und Kaze-OS-Updates zu bekommen. Geht auch später.",
        "Per installare app e ricevere gli aggiornamenti di Kaze OS. Puoi farlo anche dopo.",
        "Para instalar apps e receber as atualizações do Kaze OS. Também podes fazê-lo depois.",
    ],
    XCuenta => [
        "Tu cuenta, con tu contraseña. Será de administrador: podrás instalar apps y cambiar cualquier ajuste.",
        "El teu compte, amb la teva contrasenya. Serà d'administrador: podràs instal·lar apps i canviar qualsevol ajust.",
        "Zure kontua, zure pasahitzarekin. Administratzailea izango da: aplikazioak instalatu eta edozer alda dezakezu.",
        "A túa conta, co teu contrasinal. Será de administrador: poderás instalar apps e cambiar calquera axuste.",
        "Your account, with your password. It'll be an administrator: you can install apps and change any setting.",
        "Votre compte, avec votre mot de passe. Il sera administrateur : vous pourrez installer des applis et tout régler.",
        "Dein Konto mit deinem Passwort. Es ist ein Administrator: Du kannst Apps installieren und alles einstellen.",
        "Il tuo account, con la tua password. Sarà amministratore: potrai installare app e cambiare ogni impostazione.",
        "A tua conta, com a tua palavra-passe. Será de administrador: poderás instalar apps e mudar qualquer definição.",
    ],
    XCuentaPrueba => [
        "En el primer arranque aquí se crea tu cuenta. Ahora estás en modo prueba: puedes rellenarlo, pero no se crea nada.",
        "En el primer arrencada aquí es crea el teu compte. Ara estàs en mode de prova: pots omplir-ho, però no es crea res.",
        "Lehen abiaraztean hemen sortzen da zure kontua. Orain proba moduan zaude: bete dezakezu, baina ez da ezer sortuko.",
        "No primeiro arranque aquí créase a túa conta. Agora estás en modo proba: podes enchelo, pero non se crea nada.",
        "On first boot, your account is created here. You're in test mode now: fill it in if you like, nothing is created.",
        "Au premier démarrage, votre compte est créé ici. Vous êtes en mode test : vous pouvez remplir, rien ne sera créé.",
        "Beim ersten Start wird hier dein Konto erstellt. Du bist im Testmodus: Du kannst es ausfüllen, es wird nichts erstellt.",
        "Al primo avvio qui si crea il tuo account. Ora sei in modalità prova: puoi compilarlo, ma non si crea nulla.",
        "No primeiro arranque cria-se aqui a tua conta. Agora estás em modo de teste: podes preencher, mas nada é criado.",
    ],
    XPrivacidad => [
        "Tú decides. Lo puedes cambiar cuando quieras en Configuración.",
        "Tu decideixes. Ho pots canviar quan vulguis a Configuració.",
        "Zuk erabakitzen duzu. Nahi duzunean alda dezakezu Ezarpenetan.",
        "Ti decides. Podes cambialo cando queiras en Configuración.",
        "You decide. You can change it any time in Settings.",
        "C'est vous qui décidez. Modifiable à tout moment dans les Paramètres.",
        "Du entscheidest. Jederzeit in den Einstellungen änderbar.",
        "Decidi tu. Puoi cambiarlo quando vuoi in Impostazioni.",
        "Tu decides. Podes mudar quando quiseres nas Definições.",
    ],
    XPersonaliza => [
        "Claro u oscuro, tu color y tu fondo. Mira cómo cambia todo al momento.",
        "Clar o fosc, el teu color i el teu fons. Mira com canvia tot al moment.",
        "Argia edo iluna, zure kolorea eta zure atzealdea. Begira nola aldatzen den dena berehala.",
        "Claro ou escuro, a túa cor e o teu fondo. Mira como cambia todo ao momento.",
        "Light or dark, your color and your wallpaper. Watch it all change right away.",
        "Clair ou sombre, votre couleur et votre fond d'écran. Tout change instantanément.",
        "Hell oder dunkel, deine Farbe und dein Hintergrund. Alles ändert sich sofort.",
        "Chiaro o scuro, il tuo colore e il tuo sfondo. Guarda come cambia tutto subito.",
        "Claro ou escuro, a tua cor e o teu fundo. Vê como tudo muda na hora.",
    ],
    XEscritorio => [
        "Elige los widgets que quieres en el escritorio. Luego los puedes mover, quitar o añadir más.",
        "Tria els widgets que vols a l'escriptori. Després els pots moure, treure o afegir-ne més.",
        "Aukeratu mahaigainean nahi dituzun widgetak. Gero mugitu, kendu edo gehiago gehi ditzakezu.",
        "Escolle os widgets que queres no escritorio. Despois podes movelos, quitalos ou engadir máis.",
        "Pick the widgets you want on your desktop. You can move, remove or add more later.",
        "Choisissez les widgets du bureau. Vous pourrez ensuite les déplacer, les retirer ou en ajouter.",
        "Wähle die Widgets für deinen Desktop. Später kannst du sie verschieben, entfernen oder mehr hinzufügen.",
        "Scegli i widget che vuoi sul desktop. Poi puoi spostarli, toglierli o aggiungerne altri.",
        "Escolhe os widgets que queres no ambiente de trabalho. Depois podes movê-los, tirá-los ou juntar mais.",
    ],
    XApps => [
        "Elige las que quieras y se instalarán desde Flathub. Luego puedes añadir más.",
        "Tria les que vulguis i s'instal·laran des de Flathub. Després en pots afegir més.",
        "Aukeratu nahi dituzunak eta Flathub-etik instalatuko dira. Gero gehiago gehi ditzakezu.",
        "Escolle as que queiras e instalaranse desde Flathub. Despois podes engadir máis.",
        "Pick the ones you want and they'll be installed from Flathub. You can add more later.",
        "Choisissez celles que vous voulez, elles seront installées depuis Flathub.",
        "Wähle die gewünschten aus, sie werden von Flathub installiert.",
        "Scegli quelle che vuoi e verranno installate da Flathub. Poi puoi aggiungerne altre.",
        "Escolhe as que quiseres e serão instaladas a partir do Flathub.",
    ],
    XResumen => [
        "Repasa lo que has elegido. Puedes volver a cualquier paso para cambiarlo.",
        "Repassa el que has triat. Pots tornar a qualsevol pas per canviar-ho.",
        "Berrikusi aukeratutakoa. Edozein urratsera itzul zaitezke aldatzeko.",
        "Repasa o que escolliches. Podes volver a calquera paso para cambialo.",
        "Review your choices. You can go back to any step to change it.",
        "Vérifiez vos choix. Vous pouvez revenir à n'importe quelle étape.",
        "Prüfe deine Auswahl. Du kannst zu jedem Schritt zurück.",
        "Ricontrolla le tue scelte. Puoi tornare a qualsiasi passo.",
        "Revê o que escolheste. Podes voltar a qualquer passo para mudar.",
    ],

    // ───── Hola y botones ─────
    Bienvenida => ["Te damos la bienvenida a Kaze OS", "Et donem la benvinguda a Kaze OS", "Ongi etorri Kaze OSera", "Dámosche a benvida a Kaze OS", "Welcome to Kaze OS", "Bienvenue dans Kaze OS", "Willkommen bei Kaze OS", "Benvenuto in Kaze OS", "Bem-vindo ao Kaze OS"],
    HolaTexto => ["Vamos a dejarlo todo a tu gusto. Son solo unos minutos.", "Ho deixarem tot al teu gust. Són només uns minuts.", "Dena zure gustura utziko dugu. Minutu batzuk besterik ez.", "Imos deixalo todo ao teu gusto. Son só uns minutos.", "Let's set everything up your way. It only takes a few minutes.", "Configurons tout à votre goût. Quelques minutes suffisent.", "Wir richten alles nach deinem Geschmack ein. Dauert nur ein paar Minuten.", "Sistemiamo tutto come piace a te. Bastano pochi minuti.", "Vamos deixar tudo a teu gosto. São só uns minutos."],
    HolaPrueba => ["Así es como empieza un Kaze OS recién instalado. Pruébalo: no se tocará tu cuenta.", "Així comença un Kaze OS acabat d'instal·lar. Prova-ho: no es tocarà el teu compte.", "Honela hasten da Kaze OS berri bat. Probatu: ez da zure kontua ukituko.", "Así comeza un Kaze OS recén instalado. Próbao: non se tocará a túa conta.", "This is how a fresh Kaze OS starts. Try it: your account won't be touched.", "Voici comment démarre un Kaze OS tout neuf. Essayez : votre compte ne sera pas modifié.", "So startet ein frisch installiertes Kaze OS. Probier es aus: Dein Konto bleibt unberührt.", "Ecco come inizia un Kaze OS appena installato. Provalo: il tuo account non verrà toccato.", "É assim que começa um Kaze OS acabado de instalar. Experimenta: a tua conta não será mexida."],
    Empezar => ["Empezar", "Començar", "Hasi", "Comezar", "Get started", "Commencer", "Los geht's", "Inizia", "Começar"],
    ModoPrueba => ["Modo prueba", "Mode de prova", "Proba modua", "Modo proba", "Test mode", "Mode test", "Testmodus", "Modalità prova", "Modo de teste"],
    Salir => ["Salir de la Bienvenida", "Sortir de la Benvinguda", "Irten", "Saír da Benvida", "Leave", "Quitter", "Beenden", "Esci", "Sair"],
    Atras => ["Atrás", "Enrere", "Atzera", "Atrás", "Back", "Retour", "Zurück", "Indietro", "Voltar"],
    Siguiente => ["Siguiente", "Següent", "Hurrengoa", "Seguinte", "Next", "Suivant", "Weiter", "Avanti", "Seguinte"],
    Terminar => ["Terminar", "Acabar", "Amaitu", "Rematar", "Finish", "Terminer", "Fertigstellen", "Fine", "Concluir"],

    // ───── Región y hora ─────
    BuscarPais => ["Buscar país o región", "Cerca un país o regió", "Bilatu herrialdea edo eskualdea", "Buscar país ou rexión", "Search for a country or region", "Rechercher un pays ou une région", "Land oder Region suchen", "Cerca paese o regione", "Procurar país ou região"],
    ZonaHoraria => ["Zona horaria", "Zona horària", "Ordu-zona", "Fuso horario", "Time zone", "Fuseau horaire", "Zeitzone", "Fuso orario", "Fuso horário"],
    HoraAuto => ["Poner la hora automáticamente", "Posar l'hora automàticament", "Ordua automatikoki jarri", "Poñer a hora automaticamente", "Set the time automatically", "Régler l'heure automatiquement", "Uhrzeit automatisch einstellen", "Imposta l'ora automaticamente", "Acertar a hora automaticamente"],
    HoraAutoDetalle => ["Por Internet, siempre en punto", "Per Internet, sempre en punt", "Internet bidez, beti zehatz", "Por Internet, sempre en punto", "Over the internet, always on time", "Par Internet, toujours à l'heure", "Über das Internet, immer pünktlich", "Via Internet, sempre puntuale", "Pela Internet, sempre certa"],
    FechaHora => ["Allí son las {h} · {d}, {n} de {m}", "Allà són les {h} · {d}, {n} de {m}", "Han {h} dira · {d}, {m} {n}a", "Alí son as {h} · {d}, {n} de {m}", "It's {h} there · {d}, {m} {n}", "Il est {h} là-bas · {d} {n} {m}", "Dort ist es {h} Uhr · {d}, {n}. {m}", "Lì sono le {h} · {d} {n} {m}", "Aí são {h} · {d}, {n} de {m}"],

    // ───── Teclado ─────
    TecladoPrueba => ["Escribe aquí para probarlo: ñ, ç, @, €, ¿?…", "Escriu aquí per provar-lo: ñ, ç, @, €…", "Idatzi hemen probatzeko: ñ, ç, @, €…", "Escribe aquí para probalo: ñ, ç, @, €…", "Type here to try it: @, €, £…", "Tapez ici pour l'essayer : é, ç, @, €…", "Hier tippen zum Ausprobieren: ä, ß, @, €…", "Scrivi qui per provarla: è, ò, @, €…", "Escreve aqui para experimentar: ç, ã, @, €…"],
    TecladoNota => ["Cambia al momento: lo que escribas ya sale con el teclado elegido.", "Canvia al moment: el que escriguis ja surt amb el teclat triat.", "Berehala aldatzen da: idazten duzuna aukeratutako teklatuarekin aterako da.", "Cambia ao momento: o que escribas xa sae co teclado escollido.", "It changes right away: what you type already uses the chosen keyboard.", "Le changement est immédiat : ce que vous tapez utilise déjà ce clavier.", "Sofort aktiv: Was du tippst, nutzt schon die gewählte Tastatur.", "Cambia subito: ciò che scrivi usa già la tastiera scelta.", "Muda logo: o que escreves já sai com o teclado escolhido."],

    // ───── Red ─────
    RedMirando => ["Mirando la red…", "Mirant la xarxa…", "Sarea begiratzen…", "Mirando a rede…", "Checking the network…", "Vérification du réseau…", "Netzwerk wird geprüft…", "Controllo la rete…", "A verificar a rede…"],
    RedBuscar => ["Buscar redes otra vez", "Torna a cercar xarxes", "Bilatu sareak berriro", "Buscar redes outra vez", "Search again", "Rechercher à nouveau", "Erneut suchen", "Cerca di nuovo", "Procurar outra vez"],
    RedWifis => ["Redes wifi", "Xarxes wifi", "Wifi sareak", "Redes wifi", "Wi-Fi networks", "Réseaux Wi-Fi", "WLAN-Netze", "Reti Wi-Fi", "Redes Wi-Fi"],
    RedClave => ["Contraseña de la wifi", "Contrasenya de la wifi", "Wifiaren pasahitza", "Contrasinal da wifi", "Wi-Fi password", "Mot de passe Wi-Fi", "WLAN-Passwort", "Password Wi-Fi", "Palavra-passe do Wi-Fi"],
    RedConectar => ["Conectar", "Connecta", "Konektatu", "Conectar", "Connect", "Se connecter", "Verbinden", "Connetti", "Ligar"],
    RedConectarA => ["Conectar a {}", "Connecta a {}", "Konektatu: {}", "Conectar a {}", "Connect to {}", "Se connecter à {}", "Mit {} verbinden", "Connetti a {}", "Ligar a {}"],
    RedConectadoA => ["Conectado a {}", "Connectat a {}", "{} sarera konektatuta", "Conectado a {}", "Connected to {}", "Connecté à {}", "Verbunden mit {}", "Connesso a {}", "Ligado a {}"],
    RedPerfecto => ["Ya tienes Internet. ¡Perfecto!", "Ja tens Internet. Perfecte!", "Internet baduzu. Primeran!", "Xa tes Internet. Perfecto!", "You're online. Perfect!", "Vous êtes connecté. Parfait !", "Du bist online. Perfekt!", "Sei online. Perfetto!", "Já tens Internet. Perfeito!"],
    RedCable => ["Conectado por cable", "Connectat per cable", "Kable bidez konektatuta", "Conectado por cable", "Connected by cable", "Connecté par câble", "Per Kabel verbunden", "Connesso via cavo", "Ligado por cabo"],
    RedNoSeVe => ["No se puede ver la red", "No es pot veure la xarxa", "Ezin da sarea ikusi", "Non se pode ver a rede", "Can't see the network", "Réseau introuvable", "Netzwerk nicht verfügbar", "Rete non disponibile", "Não é possível ver a rede"],
    RedLuego => ["Puedes conectarte luego desde la barra de tareas.", "Et pots connectar després des de la barra de tasques.", "Gero konekta zaitezke ataza-barratik.", "Podes conectarte despois desde a barra de tarefas.", "You can connect later from the taskbar.", "Vous pourrez vous connecter plus tard depuis la barre des tâches.", "Du kannst dich später über die Taskleiste verbinden.", "Puoi connetterti dopo dalla barra delle applicazioni.", "Podes ligar-te depois a partir da barra de tarefas."],
    RedSin => ["Sin conexión", "Sense connexió", "Konexiorik gabe", "Sen conexión", "Not connected", "Non connecté", "Nicht verbunden", "Non connesso", "Sem ligação"],
    RedElige => ["Elige tu wifi de la lista.", "Tria la teva wifi de la llista.", "Aukeratu zure wifia zerrendatik.", "Escolle a túa wifi da lista.", "Pick your Wi-Fi from the list.", "Choisissez votre Wi-Fi dans la liste.", "Wähle dein WLAN aus der Liste.", "Scegli la tua Wi-Fi dall'elenco.", "Escolhe o teu Wi-Fi da lista."],
    RedSinNada => ["Conecta un cable de red, o sigue sin Internet y conéctate luego.", "Connecta un cable de xarxa, o continua sense Internet i connecta't després.", "Konektatu sare-kable bat, edo jarraitu Internetik gabe eta konektatu gero.", "Conecta un cable de rede, ou segue sen Internet e conéctate despois.", "Plug in a network cable, or continue offline and connect later.", "Branchez un câble réseau, ou continuez hors ligne.", "Schließe ein Netzwerkkabel an oder mach offline weiter.", "Collega un cavo di rete o continua offline.", "Liga um cabo de rede, ou continua sem Internet e liga-te depois."],
    WifiConectada => ["Conectada", "Connectada", "Konektatuta", "Conectada", "Connected", "Connecté", "Verbunden", "Connessa", "Ligada"],
    WifiProtegida => ["Protegida", "Protegida", "Babestua", "Protexida", "Secured", "Sécurisé", "Gesichert", "Protetta", "Protegida"],
    WifiAbierta => ["Abierta", "Oberta", "Irekia", "Aberta", "Open", "Ouvert", "Offen", "Aperta", "Aberta"],
    RedConectando => ["Conectando…", "Connectant…", "Konektatzen…", "Conectando…", "Connecting…", "Connexion…", "Verbinde…", "Connessione…", "A ligar…"],
    RedClaveMal => ["La contraseña no es correcta", "La contrasenya no és correcta", "Pasahitza ez da zuzena", "O contrasinal non é correcto", "Wrong password", "Mot de passe incorrect", "Falsches Passwort", "Password errata", "Palavra-passe errada"],
    RedFallo => ["No se ha podido conectar. Prueba otra vez.", "No s'ha pogut connectar. Torna-ho a provar.", "Ezin izan da konektatu. Saiatu berriro.", "Non se puido conectar. Proba outra vez.", "Couldn't connect. Try again.", "Connexion impossible. Réessayez.", "Verbindung fehlgeschlagen. Versuch es nochmal.", "Connessione non riuscita. Riprova.", "Não foi possível ligar. Tenta outra vez."],

    // ───── Cuenta ─────
    CuentaCinta => ["Modo prueba: no se creará ninguna cuenta", "Mode de prova: no es crearà cap compte", "Proba modua: ez da konturik sortuko", "Modo proba: non se creará ningunha conta", "Test mode: no account will be created", "Mode test : aucun compte ne sera créé", "Testmodus: Es wird kein Konto erstellt", "Modalità prova: non verrà creato alcun account", "Modo de teste: não será criada nenhuma conta"],
    TuNombre => ["Tu nombre", "El teu nom", "Zure izena", "O teu nome", "Your name", "Votre nom", "Dein Name", "Il tuo nome", "O teu nome"],
    EjNombre => ["Ej: Fer García", "Ex: Fer Garcia", "Adib.: Miren Etxeberria", "Ex: Uxía Castro", "E.g. Alex Smith", "Ex : Camille Martin", "Z. B. Lena Schmidt", "Es.: Giulia Rossi", "Ex.: Ana Silva"],
    Usuario => ["Nombre de usuario", "Nom d'usuari", "Erabiltzaile-izena", "Nome de usuario", "Username", "Nom d'utilisateur", "Benutzername", "Nome utente", "Nome de utilizador"],
    EjUsuario => ["Ej: fer", "Ex: fer", "Adib.: miren", "Ex: uxia", "E.g. alex", "Ex : camille", "Z. B. lena", "Es.: giulia", "Ex.: ana"],
    Clave => ["Contraseña", "Contrasenya", "Pasahitza", "Contrasinal", "Password", "Mot de passe", "Passwort", "Password", "Palavra-passe"],
    Repite => ["Repite la contraseña", "Repeteix la contrasenya", "Errepikatu pasahitza", "Repite o contrasinal", "Repeat the password", "Confirmez le mot de passe", "Passwort wiederholen", "Ripeti la password", "Repete a palavra-passe"],
    Equipo => ["Nombre del equipo", "Nom de l'equip", "Ekipoaren izena", "Nome do equipo", "PC name", "Nom de l'ordinateur", "PC-Name", "Nome del PC", "Nome do computador"],
    NotaUsuario => ["Para entrar y para tu carpeta personal.", "Per entrar i per a la teva carpeta personal.", "Sartzeko eta zure karpeta pertsonalerako.", "Para entrar e para o teu cartafol persoal.", "To sign in and for your home folder.", "Pour vous connecter et pour votre dossier personnel.", "Zum Anmelden und für deinen persönlichen Ordner.", "Per accedere e per la tua cartella personale.", "Para entrar e para a tua pasta pessoal."],
    NotaEquipo => ["Así se verá en tu red: {}", "Així es veurà a la xarxa: {}", "Horrela ikusiko da sarean: {}", "Así se verá na túa rede: {}", "How it shows on your network: {}", "Nom sur le réseau : {}", "So heißt er im Netzwerk: {}", "Così apparirà in rete: {}", "Assim aparece na tua rede: {}"],
    Apuntala => ["Apúntala bien: la necesitarás para entrar y para instalar cosas.", "Apunta-la bé: la necessitaràs per entrar i per instal·lar coses.", "Gogoratu ondo: sartzeko eta gauzak instalatzeko beharko duzu.", "Apúntao ben: precisarálo para entrar e para instalar cousas.", "Keep it safe: you'll need it to sign in and install things.", "Notez-le bien : il vous servira pour vous connecter et installer.", "Merk es dir gut: Du brauchst es zum Anmelden und Installieren.", "Annotala bene: ti servirà per accedere e installare.", "Guarda-a bem: vais precisar dela para entrar e instalar coisas."],
    PcDe => ["PC de {}", "PC de {}", "{}(r)en PCa", "PC de {}", "{}'s PC", "PC de {}", "PC von {}", "PC di {}", "PC de {}"],
    ErrNombre => ["Escribe tu nombre", "Escriu el teu nom", "Idatzi zure izena", "Escribe o teu nome", "Enter your name", "Saisissez votre nom", "Gib deinen Namen ein", "Scrivi il tuo nome", "Escreve o teu nome"],
    ErrUsuarioVacio => ["Escribe un nombre de usuario", "Escriu un nom d'usuari", "Idatzi erabiltzaile-izen bat", "Escribe un nome de usuario", "Enter a username", "Saisissez un nom d'utilisateur", "Gib einen Benutzernamen ein", "Scrivi un nome utente", "Escreve um nome de utilizador"],
    ErrUsuarioLargo => ["El nombre de usuario es demasiado largo", "El nom d'usuari és massa llarg", "Erabiltzaile-izena luzeegia da", "O nome de usuario é longo de máis", "The username is too long", "Nom d'utilisateur trop long", "Der Benutzername ist zu lang", "Il nome utente è troppo lungo", "O nome de utilizador é demasiado longo"],
    ErrUsuarioLetra => ["El nombre de usuario tiene que empezar por una letra", "El nom d'usuari ha de començar per una lletra", "Erabiltzaile-izenak letra batez hasi behar du", "O nome de usuario ten que comezar por unha letra", "The username must start with a letter", "Le nom d'utilisateur doit commencer par une lettre", "Der Benutzername muss mit einem Buchstaben beginnen", "Il nome utente deve iniziare con una lettera", "O nome de utilizador tem de começar por uma letra"],
    ErrUsuarioCaracteres => ["Solo minúsculas sin acentos, números, «-» y «_»", "Només minúscules sense accents, números, «-» i «_»", "Azentu gabeko minuskulak, zenbakiak, «-» eta «_» bakarrik", "Só minúsculas sen acentos, números, «-» e «_»", "Only lowercase letters without accents, numbers, - and _", "Uniquement minuscules sans accents, chiffres, - et _", "Nur Kleinbuchstaben ohne Akzente, Zahlen, - und _", "Solo minuscole senza accenti, numeri, - e _", "Só minúsculas sem acentos, números, - e _"],
    ErrUsuarioCogido => ["Ese nombre de usuario ya está cogido", "Aquest nom d'usuari ja existeix", "Erabiltzaile-izen hori hartuta dago", "Ese nome de usuario xa está collido", "That username is taken", "Ce nom d'utilisateur est déjà pris", "Dieser Benutzername ist vergeben", "Questo nome utente è già in uso", "Esse nome de utilizador já existe"],
    ErrClave => ["Pon una contraseña", "Posa una contrasenya", "Jarri pasahitz bat", "Pon un contrasinal", "Choose a password", "Choisissez un mot de passe", "Wähle ein Passwort", "Scegli una password", "Escolhe uma palavra-passe"],
    ErrClaves => ["Las contraseñas no coinciden", "Les contrasenyes no coincideixen", "Pasahitzak ez datoz bat", "Os contrasinais non coinciden", "The passwords don't match", "Les mots de passe ne correspondent pas", "Die Passwörter stimmen nicht überein", "Le password non coincidono", "As palavras-passe não coincidem"],
    FuerzaMuyCorta => ["Muy corta", "Molt curta", "Oso laburra", "Moi curto", "Too short", "Trop court", "Zu kurz", "Troppo corta", "Muito curta"],
    FuerzaFloja => ["Floja", "Fluixa", "Ahula", "Feble", "Weak", "Faible", "Schwach", "Debole", "Fraca"],
    FuerzaBien => ["Está bien", "Està bé", "Ondo dago", "Está ben", "Good", "Correct", "Gut", "Buona", "Boa"],
    FuerzaMuyBuena => ["Muy buena", "Molt bona", "Oso ona", "Moi bo", "Strong", "Excellent", "Sehr gut", "Ottima", "Muito boa"],

    // ───── Privacidad ─────
    PrivUbicacion => ["Ubicación", "Ubicació", "Kokapena", "Localización", "Location", "Localisation", "Standort", "Posizione", "Localização"],
    PrivUbicacionTexto => ["Las apps que lo pidan (el tiempo, los mapas…) podrán saber dónde estás.", "Les apps que ho demanin (el temps, els mapes…) podran saber on ets.", "Eskatzen duten aplikazioek (eguraldia, mapak…) jakin ahal izango dute non zauden.", "As apps que o pidan (o tempo, os mapas…) poderán saber onde estás.", "Apps that ask (weather, maps…) can know where you are.", "Les applis qui le demandent (météo, cartes…) pourront savoir où vous êtes.", "Apps, die danach fragen (Wetter, Karten…), dürfen wissen, wo du bist.", "Le app che lo chiedono (meteo, mappe…) potranno sapere dove sei.", "As apps que pedirem (tempo, mapas…) podem saber onde estás."],
    PrivAvisos => ["Notificaciones en la pantalla de bloqueo", "Notificacions a la pantalla de bloqueig", "Jakinarazpenak blokeo-pantailan", "Notificacións na pantalla de bloqueo", "Notifications on the lock screen", "Notifications sur l'écran de verrouillage", "Mitteilungen auf dem Sperrbildschirm", "Notifiche nella schermata di blocco", "Notificações no ecrã de bloqueio"],
    PrivAvisosTexto => ["Ver cuántas tienes sin desbloquear el equipo.", "Veure quantes en tens sense desbloquejar l'equip.", "Zenbat dituzun ikusi ekipoa desblokeatu gabe.", "Ver cantas tes sen desbloquear o equipo.", "See how many you have without unlocking.", "Voir combien vous en avez sans déverrouiller.", "Sehen, wie viele du hast, ohne zu entsperren.", "Vedere quante ne hai senza sbloccare.", "Ver quantas tens sem desbloquear."],
    PrivBloquear => ["Bloquear si no usas el equipo", "Bloquejar si no fas servir l'equip", "Blokeatu ekipoa erabiltzen ez baduzu", "Bloquear se non usas o equipo", "Lock when you're away", "Verrouiller en cas d'inactivité", "Sperren, wenn du weg bist", "Blocca quando non lo usi", "Bloquear quando não estás a usar"],
    PrivBloquearTexto => ["A los 5 minutos sin tocar nada. Para volver, tu contraseña.", "Als 5 minuts sense tocar res. Per tornar, la teva contrasenya.", "5 minutu ezer ukitu gabe. Itzultzeko, zure pasahitza.", "Aos 5 minutos sen tocar nada. Para volver, o teu contrasinal.", "After 5 minutes of inactivity. Your password gets you back in.", "Après 5 minutes d'inactivité. Votre mot de passe pour revenir.", "Nach 5 Minuten ohne Aktivität. Zurück mit deinem Passwort.", "Dopo 5 minuti di inattività. Per tornare, la tua password.", "Ao fim de 5 minutos sem mexer. Para voltar, a tua palavra-passe."],
    PrivCompromiso => [
        "Kaze no recoge datos tuyos: ni anuncios, ni telemetría, ni nada que mandar a nadie. Lo tuyo es tuyo.",
        "Kaze no recull dades teves: ni anuncis, ni telemetria, ni res per enviar a ningú. El que és teu és teu.",
        "Kazek ez du zure daturik biltzen: ez iragarkirik, ez telemetriarik, ez inori bidaltzeko ezer. Zurea zurea da.",
        "Kaze non recolle datos teus: nin anuncios, nin telemetría, nin nada que mandar a ninguén. O teu é teu.",
        "Kaze doesn't collect your data: no ads, no telemetry, nothing sent to anyone. What's yours is yours.",
        "Kaze ne collecte pas vos données : ni pub, ni télémétrie, rien n'est envoyé. Ce qui est à vous reste à vous.",
        "Kaze sammelt keine Daten: keine Werbung, keine Telemetrie, nichts wird verschickt. Deins bleibt deins.",
        "Kaze non raccoglie i tuoi dati: niente pubblicità, niente telemetria, niente inviato a nessuno.",
        "O Kaze não recolhe dados teus: nem anúncios, nem telemetria, nada enviado a ninguém. O que é teu é teu.",
    ],

    // ───── Personaliza ─────
    Modo => ["Modo", "Mode", "Modua", "Modo", "Mode", "Mode", "Modus", "Modalità", "Modo"],
    Oscuro => ["Oscuro", "Fosc", "Iluna", "Escuro", "Dark", "Sombre", "Dunkel", "Scuro", "Escuro"],
    Claro => ["Claro", "Clar", "Argia", "Claro", "Light", "Clair", "Hell", "Chiaro", "Claro"],
    ColorEnfasis => ["Color de énfasis", "Color d'èmfasi", "Nabarmentze-kolorea", "Cor de énfase", "Accent color", "Couleur d'accentuation", "Akzentfarbe", "Colore di risalto", "Cor de destaque"],
    Fondo => ["Fondo", "Fons", "Atzealdea", "Fondo", "Wallpaper", "Fond d'écran", "Hintergrund", "Sfondo", "Fundo"],
    Barra => ["Barra de tareas", "Barra de tasques", "Ataza-barra", "Barra de tarefas", "Taskbar", "Barre des tâches", "Taskleiste", "Barra delle applicazioni", "Barra de tarefas"],
    BarraTexto => ["Las apps en el centro (como Windows 11) o a la izquierda.", "Les apps al centre (com Windows 11) o a l'esquerra.", "Aplikazioak erdian (Windows 11 bezala) edo ezkerrean.", "As apps no centro (como Windows 11) ou á esquerda.", "Apps in the center (like Windows 11) or on the left.", "Applis au centre (comme Windows 11) ou à gauche.", "Apps in der Mitte (wie Windows 11) oder links.", "App al centro (come Windows 11) o a sinistra.", "Apps ao centro (como no Windows 11) ou à esquerda."],
    Centrada => ["Centrada", "Centrada", "Erdian", "Centrada", "Centered", "Centrée", "Mittig", "Al centro", "Centrada"],
    Izquierda => ["A la izquierda", "A l'esquerra", "Ezkerrean", "Á esquerda", "Left", "À gauche", "Links", "A sinistra", "À esquerda"],
    AcAzul => ["Azul", "Blau", "Urdina", "Azul", "Blue", "Bleu", "Blau", "Blu", "Azul"],
    AcMorado => ["Morado", "Lila", "Morea", "Morado", "Purple", "Violet", "Lila", "Viola", "Roxo"],
    AcRosa => ["Rosa", "Rosa", "Arrosa", "Rosa", "Pink", "Rose", "Rosa", "Rosa", "Rosa"],
    AcRojo => ["Rojo", "Vermell", "Gorria", "Vermello", "Red", "Rouge", "Rot", "Rosso", "Vermelho"],
    AcNaranja => ["Naranja", "Taronja", "Laranja", "Laranxa", "Orange", "Orange", "Orange", "Arancione", "Laranja"],
    AcVerde => ["Verde", "Verd", "Berdea", "Verde", "Green", "Vert", "Grün", "Verde", "Verde"],
    AcTurquesa => ["Turquesa", "Turquesa", "Turkesa", "Turquesa", "Teal", "Turquoise", "Türkis", "Turchese", "Turquesa"],
    AcGrafito => ["Grafito", "Grafit", "Grafitoa", "Grafito", "Graphite", "Graphite", "Graphit", "Grafite", "Grafite"],

    // ───── Widgets ─────
    WReloj => ["Reloj", "Rellotge", "Erlojua", "Reloxo", "Clock", "Horloge", "Uhr", "Orologio", "Relógio"],
    WRelojT => ["La hora en grande y la fecha.", "L'hora en gran i la data.", "Ordua handian eta data.", "A hora en grande e a data.", "The time, big, and the date.", "L'heure en grand et la date.", "Die Uhrzeit groß und das Datum.", "L'ora in grande e la data.", "A hora em grande e a data."],
    WTiempo => ["Tiempo", "Temps", "Eguraldia", "Tempo", "Weather", "Météo", "Wetter", "Meteo", "Tempo"],
    WTiempoT => ["El tiempo donde estás.", "El temps on ets.", "Zauden lekuko eguraldia.", "O tempo onde estás.", "The weather where you are.", "La météo là où vous êtes.", "Das Wetter, wo du bist.", "Il meteo dove sei.", "O tempo onde estás."],
    WMusica => ["Música", "Música", "Musika", "Música", "Music", "Musique", "Musik", "Musica", "Música"],
    WMusicaT => ["Lo que suena y sus controles.", "El que sona i els seus controls.", "Entzuten ari dena eta kontrolak.", "O que soa e os seus controis.", "What's playing, with controls.", "Ce qui joue, avec les commandes.", "Was gerade läuft, mit Steuerung.", "Cosa suona, con i controlli.", "O que está a tocar e os controlos."],
    WSistema => ["Sistema", "Sistema", "Sistema", "Sistema", "System", "Système", "System", "Sistema", "Sistema"],
    WSistemaT => ["Procesador, memoria y disco.", "Processador, memòria i disc.", "Prozesadorea, memoria eta diskoa.", "Procesador, memoria e disco.", "Processor, memory and disk.", "Processeur, mémoire et disque.", "Prozessor, Speicher und Festplatte.", "Processore, memoria e disco.", "Processador, memória e disco."],
    WCalendario => ["Calendario", "Calendari", "Egutegia", "Calendario", "Calendar", "Calendrier", "Kalender", "Calendario", "Calendário"],
    WCalendarioT => ["El mes, con hoy marcado.", "El mes, amb avui marcat.", "Hilabetea, gaurkoa markatuta.", "O mes, co día de hoxe marcado.", "The month, with today marked.", "Le mois, avec aujourd'hui en évidence.", "Der Monat, heute markiert.", "Il mese, con oggi evidenziato.", "O mês, com hoje assinalado."],
    WNotas => ["Notas", "Notes", "Oharrak", "Notas", "Notes", "Notes", "Notizen", "Note", "Notas"],
    WNotasT => ["Una nota rápida que se guarda sola.", "Una nota ràpida que es desa sola.", "Bere kabuz gordetzen den ohar azkarra.", "Unha nota rápida que se garda soa.", "A quick note that saves itself.", "Une note rapide enregistrée automatiquement.", "Eine schnelle Notiz, die sich selbst speichert.", "Una nota veloce che si salva da sola.", "Uma nota rápida que se guarda sozinha."],
    WidgetsNota => ["Se colocan solos a la derecha. Para moverlos: clic derecho en el escritorio → Widgets.", "Es col·loquen sols a la dreta. Per moure'ls: clic dret a l'escriptori → Widgets.", "Eskuinean jartzen dira berez. Mugitzeko: eskuineko klika mahaigainean → Widgetak.", "Colócanse sós á dereita. Para movelos: clic dereito no escritorio → Widgets.", "They go on the right on their own. To move them: right-click the desktop → Widgets.", "Ils se placent à droite. Pour les déplacer : clic droit sur le bureau → Widgets.", "Sie landen rechts. Zum Verschieben: Rechtsklick auf den Desktop → Widgets.", "Si posizionano a destra. Per spostarli: clic destro sul desktop → Widget.", "Ficam à direita. Para os mover: clique direito no ambiente de trabalho → Widgets."],

    // ───── Apps ─────
    AppsConfig => ["Se instalarán solas cuando entres (hace falta Internet). Saldrán en el menú inicio.", "S'instal·laran soles quan entris (cal Internet). Sortiran al menú d'inici.", "Sartzean instalatuko dira (Internet behar da). Hasierako menuan agertuko dira.", "Instalaranse soas cando entres (cómpre Internet). Sairán no menú de inicio.", "They'll install on their own when you sign in (needs internet). They'll show up in Start.", "Elles s'installeront à la connexion (Internet requis) et apparaîtront dans Démarrer.", "Sie werden nach der Anmeldung installiert (Internet nötig) und erscheinen im Startmenü.", "Si installeranno da sole all'accesso (serve Internet). Appariranno in Start.", "Instalam-se sozinhas quando entrares (precisa de Internet). Aparecem no menu iniciar."],
    AppsPrueba => ["Se instalarán solo para ti, por detrás. Te avisaremos cuando estén.", "S'instal·laran només per a tu, en segon pla. T'avisarem quan estiguin.", "Zuretzat bakarrik instalatuko dira, atzeko planoan. Prest daudenean abisatuko dizugu.", "Instalaranse só para ti, por detrás. Avisarémoste cando estean.", "They'll install just for you in the background. We'll let you know.", "Elles s'installeront pour vous en arrière-plan. Vous serez prévenu.", "Sie werden nur für dich im Hintergrund installiert. Wir sagen Bescheid.", "Si installeranno solo per te, in background. Ti avviseremo.", "Instalam-se só para ti, em segundo plano. Avisamos quando estiverem."],
    YaInstalada => ["Ya instalada", "Ja instal·lada", "Instalatuta", "Xa instalada", "Installed", "Installée", "Installiert", "Già installata", "Já instalada"],
    DNavegador => ["Navegador", "Navegador", "Nabigatzailea", "Navegador", "Browser", "Navigateur", "Browser", "Browser", "Navegador"],
    DNavegadorGoogle => ["Navegador de Google", "Navegador de Google", "Googleren nabigatzailea", "Navegador de Google", "Google's browser", "Navigateur de Google", "Browser von Google", "Browser di Google", "Navegador da Google"],
    DMusica => ["Música", "Música", "Musika", "Música", "Music", "Musique", "Musik", "Musica", "Música"],
    DChat => ["Chat y voz", "Xat i veu", "Txata eta ahotsa", "Chat e voz", "Chat and voice", "Chat et voix", "Chat und Sprache", "Chat e voce", "Chat e voz"],
    DJuegos => ["Juegos", "Jocs", "Jokoak", "Xogos", "Games", "Jeux", "Spiele", "Giochi", "Jogos"],
    DVideos => ["Vídeos", "Vídeos", "Bideoak", "Vídeos", "Videos", "Vidéos", "Videos", "Video", "Vídeos"],
    DDocumentos => ["Documentos", "Documents", "Dokumentuak", "Documentos", "Documents", "Documents", "Dokumente", "Documenti", "Documentos"],
    DMensajes => ["Mensajes", "Missatges", "Mezuak", "Mensaxes", "Messages", "Messages", "Nachrichten", "Messaggi", "Mensagens"],
    DGrabar => ["Grabar y emitir", "Gravar i emetre", "Grabatu eta igorri", "Gravar e emitir", "Record and stream", "Enregistrer et diffuser", "Aufnehmen und streamen", "Registra e trasmetti", "Gravar e transmitir"],
    DFotos => ["Editar fotos", "Editar fotos", "Argazkiak editatu", "Editar fotos", "Edit photos", "Retouche photo", "Fotos bearbeiten", "Modifica foto", "Editar fotos"],
    DDibujar => ["Dibujar", "Dibuixar", "Marraztu", "Debuxar", "Draw", "Dessin", "Zeichnen", "Disegno", "Desenhar"],
    DEditarVideo => ["Editar vídeo", "Editar vídeo", "Bideoa editatu", "Editar vídeo", "Edit video", "Montage vidéo", "Videoschnitt", "Montaggio video", "Editar vídeo"],
    D3d => ["3D", "3D", "3D", "3D", "3D", "3D", "3D", "3D", "3D"],
    DCrearJuegos => ["Crear juegos", "Crear jocs", "Jokoak sortu", "Crear xogos", "Make games", "Créer des jeux", "Spiele entwickeln", "Creare giochi", "Criar jogos"],
    DProgramar => ["Programar", "Programar", "Programatu", "Programar", "Code", "Programmer", "Programmieren", "Programmare", "Programar"],
    DCorreo => ["Correo", "Correu", "Posta", "Correo", "Email", "E-mail", "E-Mail", "Posta", "Correio"],
    DNotas => ["Notas", "Notes", "Oharrak", "Notas", "Notes", "Notes", "Notizen", "Note", "Notas"],
    DAudio => ["Grabar audio", "Gravar àudio", "Audioa grabatu", "Gravar audio", "Record audio", "Enregistrer du son", "Audio aufnehmen", "Registrare audio", "Gravar áudio"],
    DEpic => ["Juegos de Epic y GOG", "Jocs d'Epic i GOG", "Epic eta GOGeko jokoak", "Xogos de Epic e GOG", "Epic and GOG games", "Jeux Epic et GOG", "Epic- und GOG-Spiele", "Giochi Epic e GOG", "Jogos da Epic e GOG"],
    DWindows => ["Apps de Windows", "Apps de Windows", "Windows aplikazioak", "Apps de Windows", "Windows apps", "Applis Windows", "Windows-Apps", "App di Windows", "Apps do Windows"],

    // ───── Resumen ─────
    RRegion => ["Región y hora", "Regió i hora", "Eskualdea eta ordua", "Rexión e hora", "Region and time", "Région et heure", "Region und Zeit", "Regione e ora", "Região e hora"],
    RCuenta => ["Cuenta", "Compte", "Kontua", "Conta", "Account", "Compte", "Konto", "Account", "Conta"],
    RApariencia => ["Apariencia", "Aparença", "Itxura", "Aparencia", "Appearance", "Apparence", "Aussehen", "Aspetto", "Aparência"],
    RWidgets => ["Widgets", "Widgets", "Widgetak", "Widgets", "Widgets", "Widgets", "Widgets", "Widget", "Widgets"],
    NoSeCrea => ["No se crea (modo prueba)", "No es crea (mode de prova)", "Ez da sortzen (proba modua)", "Non se crea (modo proba)", "Not created (test mode)", "Non créé (mode test)", "Wird nicht erstellt (Testmodus)", "Non creato (modalità prova)", "Não é criada (modo de teste)"],
    NingunaMas => ["Ninguna más", "Cap més", "Bat ere ez", "Ningunha máis", "None", "Aucune autre", "Keine weiteren", "Nessun'altra", "Nenhuma mais"],
    NParaInstalar => ["{} para instalar", "{} per instal·lar", "{} instalatzeko", "{} para instalar", "{} to install", "{} à installer", "{} zu installieren", "{} da installare", "{} para instalar"],
    UbicacionSi => ["Ubicación sí", "Ubicació sí", "Kokapena bai", "Localización si", "Location on", "Localisation activée", "Standort an", "Posizione sì", "Localização sim"],
    UbicacionNo => ["Ubicación no", "Ubicació no", "Kokapena ez", "Localización non", "Location off", "Localisation désactivée", "Standort aus", "Posizione no", "Localização não"],
    NingunWidget => ["Ninguno", "Cap", "Bat ere ez", "Ningún", "None", "Aucun", "Keine", "Nessuno", "Nenhum"],
    Cambiar => ["Cambiar", "Canvia", "Aldatu", "Cambiar", "Change", "Modifier", "Ändern", "Cambia", "Mudar"],

    // ───── El final ─────
    Preparando => ["Preparándolo todo", "Preparant-ho tot", "Dena prestatzen", "Preparándoo todo", "Getting everything ready", "Préparation en cours", "Alles wird vorbereitet", "Prepariamo tutto", "A preparar tudo"],
    PreparandoTexto => ["Esto tarda solo un momento. No apagues el equipo.", "Només triga un moment. No apaguis l'equip.", "Une bat besterik ez da. Ez itzali ekipoa.", "Só leva un momento. Non apagues o equipo.", "This only takes a moment. Don't turn off your PC.", "Cela ne prend qu'un instant. N'éteignez pas l'ordinateur.", "Das dauert nur einen Moment. Schalte den PC nicht aus.", "Ci vuole solo un attimo. Non spegnere il PC.", "Só demora um momento. Não desligues o computador."],
    TareaCuenta => ["Creando tu cuenta", "Creant el teu compte", "Zure kontua sortzen", "Creando a túa conta", "Creating your account", "Création de votre compte", "Konto wird erstellt", "Creazione dell'account", "A criar a tua conta"],
    TareaIdioma => ["Poniendo el idioma", "Posant la llengua", "Hizkuntza jartzen", "Poñendo o idioma", "Setting the language", "Réglage de la langue", "Sprache wird eingestellt", "Impostazione della lingua", "A definir o idioma"],
    TareaTeclado => ["Configurando el teclado", "Configurant el teclat", "Teklatua konfiguratzen", "Configurando o teclado", "Setting up the keyboard", "Configuration du clavier", "Tastatur wird eingerichtet", "Configurazione della tastiera", "A configurar o teclado"],
    TareaHora => ["Ajustando la fecha y la hora", "Ajustant la data i l'hora", "Data eta ordua doitzen", "Axustando a data e a hora", "Setting the date and time", "Réglage de la date et de l'heure", "Datum und Uhrzeit werden eingestellt", "Impostazione di data e ora", "A acertar a data e a hora"],
    TareaEquipo => ["Poniéndole nombre al equipo", "Posant nom a l'equip", "Ekipoari izena jartzen", "Poñéndolle nome ao equipo", "Naming your PC", "Nommage de l'ordinateur", "PC wird benannt", "Assegnazione del nome al PC", "A dar nome ao computador"],
    TareaPreferencias => ["Guardando tus preferencias", "Desant les teves preferències", "Zure hobespenak gordetzen", "Gardando as túas preferencias", "Saving your preferences", "Enregistrement de vos préférences", "Einstellungen werden gespeichert", "Salvataggio delle preferenze", "A guardar as tuas preferências"],
    TareaApps => ["Instalando {} por detrás", "Instal·lant {} en segon pla", "{} instalatzen atzeko planoan", "Instalando {} por detrás", "Installing {} in the background", "Installation de {} en arrière-plan", "{} werden im Hintergrund installiert", "Installazione di {} in background", "A instalar {} em segundo plano"],
    TeAvisaremos => ["Te avisaremos cuando estén", "T'avisarem quan estiguin", "Prest daudenean abisatuko dizugu", "Avisarémoste cando estean", "We'll let you know", "Vous serez prévenu", "Wir sagen Bescheid", "Ti avviseremo", "Avisamos quando estiverem"],
    NotaPrueba => ["En modo prueba no se tocan tu cuenta, el idioma, el teclado, la hora ni el nombre del equipo.", "En mode de prova no es toquen el teu compte, la llengua, el teclat, l'hora ni el nom de l'equip.", "Proba moduan ez dira ukitzen zure kontua, hizkuntza, teklatua, ordua edo ekipoaren izena.", "En modo proba non se tocan a túa conta, o idioma, o teclado, a hora nin o nome do equipo.", "In test mode your account, language, keyboard, time and PC name are left alone.", "En mode test, compte, langue, clavier, heure et nom de l'ordinateur ne changent pas.", "Im Testmodus bleiben Konto, Sprache, Tastatur, Uhrzeit und PC-Name unverändert.", "In modalità prova account, lingua, tastiera, ora e nome del PC non cambiano.", "Em modo de teste não se mexe na conta, idioma, teclado, hora nem nome do computador."],
    ErrCuentaTitulo => ["No se ha podido crear tu cuenta", "No s'ha pogut crear el teu compte", "Ezin izan da zure kontua sortu", "Non se puido crear a túa conta", "Couldn't create your account", "Impossible de créer votre compte", "Konto konnte nicht erstellt werden", "Impossibile creare l'account", "Não foi possível criar a tua conta"],
    ErrCuentaTexto => ["Vuelve atrás, revisa tus datos y prueba otra vez.", "Torna enrere, revisa les dades i torna-ho a provar.", "Itzuli atzera, berrikusi datuak eta saiatu berriro.", "Volve atrás, revisa os teus datos e proba outra vez.", "Go back, check your details and try again.", "Revenez en arrière, vérifiez et réessayez.", "Geh zurück, prüfe deine Angaben und versuch es nochmal.", "Torna indietro, controlla i dati e riprova.", "Volta atrás, revê os teus dados e tenta outra vez."],
    VolverCuenta => ["Volver a la cuenta", "Tornar al compte", "Itzuli kontura", "Volver á conta", "Back to account", "Retour au compte", "Zurück zum Konto", "Torna all'account", "Voltar à conta"],
    TodoListo => ["¡Todo listo!", "Tot a punt!", "Dena prest!", "Todo listo!", "All set!", "Tout est prêt !", "Alles fertig!", "Tutto pronto!", "Tudo pronto!"],
    TodoListoNombre => ["¡Todo listo, {}!", "Tot a punt, {}!", "Dena prest, {}!", "Todo listo, {}!", "All set, {}!", "Tout est prêt, {} !", "Alles fertig, {}!", "Tutto pronto, {}!", "Tudo pronto, {}!"],
    TodoListoTexto => ["Ya puedes empezar: entras directamente, sin contraseña esta vez. Si has elegido apps, se instalarán solas en un rato.", "Ja pots començar: entres directament, sense contrasenya aquesta vegada. Si has triat apps, s'instal·laran soles d'aquí a una estona.", "Has zaitezke: zuzenean sartuko zara, oraingoan pasahitzik gabe. Aplikazioak aukeratu badituzu, laster instalatuko dira.", "Xa podes comezar: entras directamente, sen contrasinal esta vez. Se escolliches apps, instalaranse soas nun anaco.", "You're ready: you'll go straight in, no password this time. Any apps you picked will install shortly.", "C'est parti : vous entrez directement, sans mot de passe cette fois. Les applis choisies s'installeront bientôt.", "Los geht's: Diesmal kommst du ohne Passwort direkt rein. Gewählte Apps werden gleich installiert.", "Puoi iniziare: entri direttamente, senza password questa volta. Le app scelte si installeranno a breve.", "Já podes começar: entras diretamente, sem palavra-passe desta vez. As apps escolhidas instalam-se daqui a pouco."],
    EmpezarKaze => ["Empezar a usar Kaze", "Començar a fer servir Kaze", "Hasi Kaze erabiltzen", "Comezar a usar Kaze", "Start using Kaze", "Commencer à utiliser Kaze", "Kaze verwenden", "Inizia a usare Kaze", "Começar a usar o Kaze"],
    AsiDeFacil => ["¡Así de fácil!", "Així de fàcil!", "Hain erraza!", "Así de doado!", "That's it!", "C'est tout !", "So einfach!", "Tutto qui!", "É assim tão fácil!"],
    AsiTexto => ["Esto es lo que verá quien instale Kaze OS por primera vez.", "Això és el que veurà qui instal·li Kaze OS per primer cop.", "Hau ikusiko du Kaze OS lehen aldiz instalatzen duenak.", "Isto é o que verá quen instale Kaze OS por primeira vez.", "This is what people see when they install Kaze OS for the first time.", "Voici ce que verra quiconque installe Kaze OS pour la première fois.", "Das sieht, wer Kaze OS zum ersten Mal installiert.", "Questo è ciò che vedrà chi installa Kaze OS per la prima volta.", "É isto que vê quem instala o Kaze OS pela primeira vez."],
    Cerrar => ["Cerrar", "Tancar", "Itxi", "Pechar", "Close", "Fermer", "Schließen", "Chiudi", "Fechar"],
    UnMomento => ["Un momento…", "Un moment…", "Une bat…", "Un momento…", "One moment…", "Un instant…", "Einen Moment…", "Un attimo…", "Um momento…"],
    NoTerminar => ["No se ha podido terminar: {}", "No s'ha pogut acabar: {}", "Ezin izan da amaitu: {}", "Non se puido rematar: {}", "Couldn't finish: {}", "Impossible de terminer : {}", "Fertigstellen fehlgeschlagen: {}", "Impossibile finire: {}", "Não foi possível concluir: {}"],
    UnaApp => ["1 app", "1 app", "Aplikazio 1", "1 app", "1 app", "1 appli", "1 App", "1 app", "1 app"],
    CuantasApps => ["{} apps", "{} apps", "{} aplikazio", "{} apps", "{} apps", "{} applis", "{} Apps", "{} app", "{} apps"],
    AppsListas => ["Apps instaladas", "Apps instal·lades", "Aplikazioak instalatuta", "Apps instaladas", "Apps installed", "Applis installées", "Apps installiert", "App installate", "Apps instaladas"],
    AppsListasTexto => ["Ya tienes {} en el menú inicio.", "Ja tens {} al menú d'inici.", "{} dituzu hasierako menuan.", "Xa tes {} no menú de inicio.", "{} now in your Start menu.", "{} dans le menu Démarrer.", "{} jetzt im Startmenü.", "{} ora nel menu Start.", "Já tens {} no menu iniciar."],
    AppsMal => ["Algunas apps no se han instalado", "Algunes apps no s'han instal·lat", "Aplikazio batzuk ez dira instalatu", "Algunhas apps non se instalaron", "Some apps weren't installed", "Certaines applis n'ont pas été installées", "Einige Apps wurden nicht installiert", "Alcune app non sono state installate", "Algumas apps não foram instaladas"],
    AppsMalTexto => ["No se han podido instalar: {}", "No s'han pogut instal·lar: {}", "Ezin izan dira instalatu: {}", "Non se puideron instalar: {}", "Couldn't install: {}", "Échec de l'installation : {}", "Nicht installiert: {}", "Non installate: {}", "Não foi possível instalar: {}"],

    // ───── Errores del sistema ─────
    ErrPermiso => ["No hay permiso (falta la regla de la Bienvenida)", "No hi ha permís (falta la regla de la Benvinguda)", "Ez dago baimenik", "Non hai permiso", "Not allowed (the welcome rule is missing)", "Non autorisé", "Keine Berechtigung", "Permesso negato", "Sem permissão"],
    ErrServicio => ["El servicio del sistema no está", "El servei del sistema no hi és", "Sistemaren zerbitzua ez dago", "O servizo do sistema non está", "The system service isn't available", "Le service système est absent", "Der Systemdienst fehlt", "Il servizio di sistema non c'è", "O serviço do sistema não está disponível"],
    ErrCifrar => ["No se ha podido cifrar la contraseña", "No s'ha pogut xifrar la contrasenya", "Ezin izan da pasahitza zifratu", "Non se puido cifrar o contrasinal", "Couldn't encrypt the password", "Impossible de chiffrer le mot de passe", "Passwort konnte nicht verschlüsselt werden", "Impossibile cifrare la password", "Não foi possível cifrar a palavra-passe"],
}

/// Días de la semana (de lunes a domingo).
pub fn dia(numero: usize) -> &'static str {
    const DIAS: [[&str; 7]; 9] = [
        ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
        ["dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte", "diumenge"],
        ["astelehena", "asteartea", "asteazkena", "osteguna", "ostirala", "larunbata", "igandea"],
        ["luns", "martes", "mércores", "xoves", "venres", "sábado", "domingo"],
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
        ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"],
    ];
    DIAS[actual() as usize][numero.min(6)]
}

/// Meses (de enero a diciembre). En euskera, ya con su "-ren" ("azaroaren 29a").
pub fn mes(numero: usize) -> &'static str {
    const MESES: [[&str; 12]; 9] = [
        ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        ["gener", "febrer", "març", "abril", "maig", "juny", "juliol", "agost", "setembre", "octubre", "novembre", "desembre"],
        ["urtarrilaren", "otsailaren", "martxoaren", "apirilaren", "maiatzaren", "ekainaren", "uztailaren", "abuztuaren", "irailaren", "urriaren", "azaroaren", "abenduaren"],
        ["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
        ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
    ];
    MESES[actual() as usize][numero.min(11)]
}

/// El nombre de un país en la lengua de ahora.
pub fn pais(codigo: &str) -> &'static str {
    const PAISES: &[(&str, [&str; 9])] = &[
        ("ES", ["España", "Espanya", "Espainia", "España", "Spain", "Espagne", "Spanien", "Spagna", "Espanha"]),
        ("AD", ["Andorra", "Andorra", "Andorra", "Andorra", "Andorra", "Andorre", "Andorra", "Andorra", "Andorra"]),
        ("MX", ["México", "Mèxic", "Mexiko", "México", "Mexico", "Mexique", "Mexiko", "Messico", "México"]),
        ("AR", ["Argentina", "Argentina", "Argentina", "Arxentina", "Argentina", "Argentine", "Argentinien", "Argentina", "Argentina"]),
        ("BO", ["Bolivia", "Bolívia", "Bolivia", "Bolivia", "Bolivia", "Bolivie", "Bolivien", "Bolivia", "Bolívia"]),
        ("CL", ["Chile", "Xile", "Txile", "Chile", "Chile", "Chili", "Chile", "Cile", "Chile"]),
        ("CO", ["Colombia", "Colòmbia", "Kolonbia", "Colombia", "Colombia", "Colombie", "Kolumbien", "Colombia", "Colômbia"]),
        ("CR", ["Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica", "Costa Rica"]),
        ("CU", ["Cuba", "Cuba", "Kuba", "Cuba", "Cuba", "Cuba", "Kuba", "Cuba", "Cuba"]),
        ("EC", ["Ecuador", "Equador", "Ekuador", "Ecuador", "Ecuador", "Équateur", "Ecuador", "Ecuador", "Equador"]),
        ("SV", ["El Salvador", "El Salvador", "El Salvador", "O Salvador", "El Salvador", "Salvador", "El Salvador", "El Salvador", "El Salvador"]),
        ("GQ", ["Guinea Ecuatorial", "Guinea Equatorial", "Ekuatore Ginea", "Guinea Ecuatorial", "Equatorial Guinea", "Guinée équatoriale", "Äquatorialguinea", "Guinea Equatoriale", "Guiné Equatorial"]),
        ("GT", ["Guatemala", "Guatemala", "Guatemala", "Guatemala", "Guatemala", "Guatemala", "Guatemala", "Guatemala", "Guatemala"]),
        ("HN", ["Honduras", "Hondures", "Honduras", "Honduras", "Honduras", "Honduras", "Honduras", "Honduras", "Honduras"]),
        ("NI", ["Nicaragua", "Nicaragua", "Nikaragua", "Nicaragua", "Nicaragua", "Nicaragua", "Nicaragua", "Nicaragua", "Nicarágua"]),
        ("PA", ["Panamá", "Panamà", "Panama", "Panamá", "Panama", "Panama", "Panama", "Panama", "Panamá"]),
        ("PY", ["Paraguay", "Paraguai", "Paraguai", "Paraguai", "Paraguay", "Paraguay", "Paraguay", "Paraguay", "Paraguai"]),
        ("PE", ["Perú", "Perú", "Peru", "Perú", "Peru", "Pérou", "Peru", "Perù", "Peru"]),
        ("PR", ["Puerto Rico", "Puerto Rico", "Puerto Rico", "Porto Rico", "Puerto Rico", "Porto Rico", "Puerto Rico", "Porto Rico", "Porto Rico"]),
        ("DO", ["República Dominicana", "República Dominicana", "Dominikar Errepublika", "República Dominicana", "Dominican Republic", "République dominicaine", "Dominikanische Republik", "Repubblica Dominicana", "República Dominicana"]),
        ("UY", ["Uruguay", "Uruguai", "Uruguai", "Uruguai", "Uruguay", "Uruguay", "Uruguay", "Uruguay", "Uruguai"]),
        ("VE", ["Venezuela", "Veneçuela", "Venezuela", "Venezuela", "Venezuela", "Venezuela", "Venezuela", "Venezuela", "Venezuela"]),
        ("US", ["Estados Unidos", "Estats Units", "Ameriketako Estatu Batuak", "Estados Unidos", "United States", "États-Unis", "Vereinigte Staaten", "Stati Uniti", "Estados Unidos"]),
        ("CA", ["Canadá", "Canadà", "Kanada", "Canadá", "Canada", "Canada", "Kanada", "Canada", "Canadá"]),
        ("BR", ["Brasil", "Brasil", "Brasil", "Brasil", "Brazil", "Brésil", "Brasilien", "Brasile", "Brasil"]),
        ("PT", ["Portugal", "Portugal", "Portugal", "Portugal", "Portugal", "Portugal", "Portugal", "Portogallo", "Portugal"]),
        ("FR", ["Francia", "França", "Frantzia", "Francia", "France", "France", "Frankreich", "Francia", "França"]),
        ("DE", ["Alemania", "Alemanya", "Alemania", "Alemaña", "Germany", "Allemagne", "Deutschland", "Germania", "Alemanha"]),
        ("IT", ["Italia", "Itàlia", "Italia", "Italia", "Italy", "Italie", "Italien", "Italia", "Itália"]),
        ("GB", ["Reino Unido", "Regne Unit", "Erresuma Batua", "Reino Unido", "United Kingdom", "Royaume-Uni", "Vereinigtes Königreich", "Regno Unito", "Reino Unido"]),
        ("IE", ["Irlanda", "Irlanda", "Irlanda", "Irlanda", "Ireland", "Irlande", "Irland", "Irlanda", "Irlanda"]),
        ("NL", ["Países Bajos", "Països Baixos", "Herbehereak", "Países Baixos", "Netherlands", "Pays-Bas", "Niederlande", "Paesi Bassi", "Países Baixos"]),
        ("BE", ["Bélgica", "Bèlgica", "Belgika", "Bélxica", "Belgium", "Belgique", "Belgien", "Belgio", "Bélgica"]),
        ("CH", ["Suiza", "Suïssa", "Suitza", "Suíza", "Switzerland", "Suisse", "Schweiz", "Svizzera", "Suíça"]),
        ("AT", ["Austria", "Àustria", "Austria", "Austria", "Austria", "Autriche", "Österreich", "Austria", "Áustria"]),
        ("SE", ["Suecia", "Suècia", "Suedia", "Suecia", "Sweden", "Suède", "Schweden", "Svezia", "Suécia"]),
        ("NO", ["Noruega", "Noruega", "Norvegia", "Noruega", "Norway", "Norvège", "Norwegen", "Norvegia", "Noruega"]),
        ("DK", ["Dinamarca", "Dinamarca", "Danimarka", "Dinamarca", "Denmark", "Danemark", "Dänemark", "Danimarca", "Dinamarca"]),
        ("PL", ["Polonia", "Polònia", "Polonia", "Polonia", "Poland", "Pologne", "Polen", "Polonia", "Polónia"]),
        ("GR", ["Grecia", "Grècia", "Grezia", "Grecia", "Greece", "Grèce", "Griechenland", "Grecia", "Grécia"]),
        ("MA", ["Marruecos", "Marroc", "Maroko", "Marrocos", "Morocco", "Maroc", "Marokko", "Marocco", "Marrocos"]),
        ("JP", ["Japón", "Japó", "Japonia", "Xapón", "Japan", "Japon", "Japan", "Giappone", "Japão"]),
        ("AU", ["Australia", "Austràlia", "Australia", "Australia", "Australia", "Australie", "Australien", "Australia", "Austrália"]),
    ];
    PAISES
        .iter()
        .find(|(c, _)| *c == codigo)
        .map(|(_, nombres)| nombres[actual() as usize])
        .unwrap_or("")
}

/// El nombre de una distribución de teclado ("es", "es:cat", "us:intl"…).
pub fn teclado(clave: &str) -> &'static str {
    const TECLADOS: &[(&str, [&str; 9])] = &[
        ("es", ["Español (España)", "Espanyol (Espanya)", "Gaztelania (Espainia)", "Español (España)", "Spanish (Spain)", "Espagnol (Espagne)", "Spanisch (Spanien)", "Spagnolo (Spagna)", "Espanhol (Espanha)"]),
        ("latam", ["Español (Latinoamérica)", "Espanyol (Llatinoamèrica)", "Gaztelania (Latinoamerika)", "Español (Latinoamérica)", "Spanish (Latin America)", "Espagnol (Amérique latine)", "Spanisch (Lateinamerika)", "Spagnolo (America Latina)", "Espanhol (América Latina)"]),
        ("es:cat", ["Catalán", "Català", "Katalana", "Catalán", "Catalan", "Catalan", "Katalanisch", "Catalano", "Catalão"]),
        ("us", ["Inglés (Estados Unidos)", "Anglès (Estats Units)", "Ingelesa (AEB)", "Inglés (Estados Unidos)", "English (US)", "Anglais (États-Unis)", "Englisch (USA)", "Inglese (USA)", "Inglês (EUA)"]),
        ("us:intl", ["Inglés (EE. UU., internacional)", "Anglès (EUA, internacional)", "Ingelesa (AEB, nazioartekoa)", "Inglés (EUA, internacional)", "English (US, international)", "Anglais (US, international)", "Englisch (USA, international)", "Inglese (USA, internazionale)", "Inglês (EUA, internacional)"]),
        ("gb", ["Inglés (Reino Unido)", "Anglès (Regne Unit)", "Ingelesa (Erresuma Batua)", "Inglés (Reino Unido)", "English (UK)", "Anglais (Royaume-Uni)", "Englisch (Großbritannien)", "Inglese (Regno Unito)", "Inglês (Reino Unido)"]),
        ("fr", ["Francés", "Francès", "Frantsesa", "Francés", "French", "Français", "Französisch", "Francese", "Francês"]),
        ("de", ["Alemán", "Alemany", "Alemana", "Alemán", "German", "Allemand", "Deutsch", "Tedesco", "Alemão"]),
        ("it", ["Italiano", "Italià", "Italiera", "Italiano", "Italian", "Italien", "Italienisch", "Italiano", "Italiano"]),
        ("pt", ["Portugués (Portugal)", "Portuguès (Portugal)", "Portugesa (Portugal)", "Portugués (Portugal)", "Portuguese (Portugal)", "Portugais (Portugal)", "Portugiesisch (Portugal)", "Portoghese (Portogallo)", "Português (Portugal)"]),
        ("br", ["Portugués (Brasil)", "Portuguès (Brasil)", "Portugesa (Brasil)", "Portugués (Brasil)", "Portuguese (Brazil)", "Portugais (Brésil)", "Portugiesisch (Brasilien)", "Portoghese (Brasile)", "Português (Brasil)"]),
    ];
    TECLADOS
        .iter()
        .find(|(c, _)| *c == clave)
        .map(|(_, nombres)| nombres[actual() as usize])
        .unwrap_or("")
}

/// El nombre de un color de énfasis.
pub fn acento(acento: kaze_ipc::Acento) -> &'static str {
    use kaze_ipc::Acento::*;
    t(match acento {
        Azul => T::AcAzul,
        Morado => T::AcMorado,
        Rosa => T::AcRosa,
        Rojo => T::AcRojo,
        Naranja => T::AcNaranja,
        Verde => T::AcVerde,
        Turquesa => T::AcTurquesa,
        Grafito => T::AcGrafito,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todo_traducido() {
        for lengua in [Lengua::Es, Lengua::Ca, Lengua::Eu, Lengua::Gl, Lengua::En, Lengua::Fr, Lengua::De, Lengua::It, Lengua::Pt] {
            poner(lengua);
            for clave in TODAS {
                let texto = t(*clave);
                assert!(!texto.trim().is_empty(), "{clave:?} en {lengua:?}");
                // Los huecos {} tienen que ser los mismos en todas las lenguas
                assert_eq!(texto.matches("{}").count(), tabla(*clave)[0].matches("{}").count(), "{clave:?} en {lengua:?}");
            }
            for codigo in crate::bienvenida::datos::PAISES.iter().map(|p| p.codigo) {
                assert!(!pais(codigo).is_empty(), "{codigo} en {lengua:?}");
            }
            for clave in crate::bienvenida::datos::TECLADOS.iter().map(|t| t.clave) {
                assert!(!teclado(clave).is_empty(), "{clave} en {lengua:?}");
            }
        }
        poner(Lengua::Es);
        assert_eq!(tf(T::PasoDe, &["3", "10", "Teclado"]), "Paso 3 de 10 · Teclado");
        assert_eq!(Lengua::de_idioma("ca_ES"), Lengua::Ca);
        assert_eq!(Lengua::de_idioma("es_MX"), Lengua::Es);
    }
}
