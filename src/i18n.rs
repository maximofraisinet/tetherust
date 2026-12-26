use crate::model::Language;

pub struct Strings {
    // Header
    pub mode_serial: &'static str,
    pub mode_parallel: &'static str,
    pub max_label: &'static str,
    pub retry_label: &'static str,
    pub auto_resume: &'static str,
    pub auto_resume_tooltip: &'static str,
    pub folder_btn: &'static str,
    pub default_folder_tooltip_prefix: &'static str,
    pub pick_folder_title: &'static str,
    pub theme_to_dark_tooltip: &'static str,
    pub theme_to_light_tooltip: &'static str,
    pub lang_toggle_tooltip: &'static str,

    // Footer status bar
    pub stat_active: &'static str,
    pub stat_queued: &'static str,
    pub stat_waiting: &'static str,
    pub stat_completed: &'static str,

    // Missing wget banner
    pub wget_missing_prefix: &'static str,
    pub wget_missing_hint: &'static str,

    // Input section
    pub new_download_label: &'static str,
    pub url_placeholder: &'static str,
    pub download_btn: &'static str,
    pub checking_btn: &'static str,
    pub checking_status_prefix: &'static str,

    // Queue section
    pub queue_heading: &'static str,
    pub clear_completed: &'static str,
    pub pause_all: &'static str,
    pub resume_all: &'static str,
    pub empty_heading: &'static str,
    pub empty_body: &'static str,

    // Download card statuses & tooltips
    pub status_queued: &'static str,
    pub status_downloading: &'static str,
    pub status_paused: &'static str,
    pub status_completed: &'static str,
    pub status_failed: &'static str,
    pub move_down_tooltip: &'static str,
    pub move_up_tooltip: &'static str,
    pub move_top_tooltip: &'static str,

    // Download card actions
    pub pause_btn: &'static str,
    pub retry_now_btn: &'static str,
    pub resume_btn: &'static str,
    pub logs_word: &'static str,
    pub hide_logs_word: &'static str,
    pub open_folder_btn: &'static str,
    pub remove_btn: &'static str,
    pub remove_only_btn: &'static str,
    pub remove_only_tooltip: &'static str,
    pub delete_file_btn: &'static str,
    pub delete_file_tooltip: &'static str,
    pub cancel_btn: &'static str,

    // Verbose logs
    pub verbose_logs_title: &'static str,
    pub copy_btn: &'static str,
    pub no_logs_yet: &'static str,

    // Confirm modal
    pub confirm_title: &'static str,
    pub total_size_label: &'static str,
    pub unknown_size: &'static str,
    pub supports_resume: &'static str,
    pub resume_not_announced: &'static str,
    pub type_label: &'static str,
    pub file_label: &'static str,
    pub file_placeholder: &'static str,
    pub destination_label: &'static str,
    pub destination_placeholder: &'static str,
    pub choose_btn: &'static str,
    pub insert_top_label: &'static str,
    pub http_headers_label: &'static str,
    pub confirm_and_download_btn: &'static str,

    // Error modal
    pub error_title: &'static str,
    pub error_subtitle: &'static str,
    pub retry_btn: &'static str,
    pub close_btn: &'static str,
}

const EN: Strings = Strings {
    mode_serial: "SERIAL",
    mode_parallel: "PARALLEL",
    max_label: "MAX",
    retry_label: "RETRY",
    auto_resume: "AUTO-RESUME",
    auto_resume_tooltip: "Automatically resume active downloads when opening tetherust",
    folder_btn: "FOLDER",
    default_folder_tooltip_prefix: "Default folder:",
    pick_folder_title: "Select download folder",
    theme_to_dark_tooltip: "Switch to dark theme (Midnight Roast)",
    theme_to_light_tooltip: "Switch to light theme (Parchment)",
    lang_toggle_tooltip: "Language: English — click to switch to Spanish",

    stat_active: "ACTIVE",
    stat_queued: "QUEUED",
    stat_waiting: "WAITING",
    stat_completed: "COMPLETED",

    wget_missing_prefix: "WGET WAS NOT FOUND ON THIS SYSTEM:",
    wget_missing_hint: "Install it with: sudo apt install wget",

    new_download_label: "NEW DOWNLOAD",
    url_placeholder: "Paste a download link and press Download...",
    download_btn: "DOWNLOAD",
    checking_btn: "CHECKING...",
    checking_status_prefix: "Inspecting headers and file size for",

    queue_heading: "DOWNLOAD QUEUE",
    clear_completed: "CLEAR COMPLETED",
    pause_all: "PAUSE ALL",
    resume_all: "RESUME ALL",
    empty_heading: "NO DOWNLOADS IN QUEUE",
    empty_body: "Paste a link above and press Download to verify its size and add it to the queue.\nIf your connection drops, tetherust preserves progress and retries automatically.",

    status_queued: "QUEUED",
    status_downloading: "DOWNLOADING",
    status_paused: "PAUSED",
    status_completed: "COMPLETED",
    status_failed: "ERROR",
    move_down_tooltip: "Lower priority",
    move_up_tooltip: "Raise priority",
    move_top_tooltip: "Move to top of queue",

    pause_btn: "PAUSE",
    retry_now_btn: "RETRY NOW",
    resume_btn: "RESUME",
    logs_word: "LOGS",
    hide_logs_word: "HIDE LOGS",
    open_folder_btn: "OPEN FOLDER",
    remove_btn: "REMOVE",
    remove_only_btn: "REMOVE ONLY",
    remove_only_tooltip: "Remove from list while keeping the file on disk",
    delete_file_btn: "DELETE FILE",
    delete_file_tooltip: "Remove from list and delete the file from disk",
    cancel_btn: "CANCEL",

    verbose_logs_title: "VERBOSE WGET OUTPUT",
    copy_btn: "COPY",
    no_logs_yet: "(no output yet)",

    confirm_title: "CONFIRM DOWNLOAD",
    total_size_label: "TOTAL SIZE",
    unknown_size: "Unknown",
    supports_resume: "RESUME SUPPORTED",
    resume_not_announced: "RESUME NOT ANNOUNCED",
    type_label: "Type",
    file_label: "FILE",
    file_placeholder: "Filename",
    destination_label: "DESTINATION",
    destination_placeholder: "Destination folder",
    choose_btn: "CHOOSE",
    insert_top_label: "Add to top of queue (priority #1)",
    http_headers_label: "VIEW HTTP HEADERS (WGET --SPIDER)",
    confirm_and_download_btn: "CONFIRM & DOWNLOAD",

    error_title: "LINK CHECK FAILED",
    error_subtitle: "Could not verify the requested file:",
    retry_btn: "RETRY",
    close_btn: "CLOSE",
};

const ES: Strings = Strings {
    mode_serial: "SERIE",
    mode_parallel: "PARALELO",
    max_label: "MÁX",
    retry_label: "REINTENTO",
    auto_resume: "AUTO-REANUDAR",
    auto_resume_tooltip: "Retomar descargas activas automáticamente al abrir tetherust",
    folder_btn: "CARPETA",
    default_folder_tooltip_prefix: "Carpeta por defecto:",
    pick_folder_title: "Seleccionar carpeta de descarga",
    theme_to_dark_tooltip: "Cambiar a modo oscuro (Midnight Roast)",
    theme_to_light_tooltip: "Cambiar a modo claro (Parchment)",
    lang_toggle_tooltip: "Idioma: Español — clic para cambiar a inglés",

    stat_active: "ACTIVAS",
    stat_queued: "EN COLA",
    stat_waiting: "ESPERANDO RED",
    stat_completed: "COMPLETADAS",

    wget_missing_prefix: "NO SE ENCONTRÓ WGET EN EL SISTEMA:",
    wget_missing_hint: "Instalalo con: sudo apt install wget",

    new_download_label: "NUEVA DESCARGA",
    url_placeholder: "Pegá el enlace de descarga y presioná Descargar...",
    download_btn: "DESCARGAR",
    checking_btn: "VERIFICANDO...",
    checking_status_prefix: "Consultando cabeceras y tamaño de",

    queue_heading: "COLA DE DESCARGAS",
    clear_completed: "LIMPIAR COMPLETADAS",
    pause_all: "PAUSAR TODO",
    resume_all: "REANUDAR TODO",
    empty_heading: "SIN DESCARGAS EN LA COLA",
    empty_body: "Pegá un enlace arriba y presioná Descargar para verificar su tamaño y agregarlo.\nSi se corta internet, tetherust guarda el progreso y reintenta automáticamente.",

    status_queued: "EN COLA",
    status_downloading: "DESCARGANDO",
    status_paused: "PAUSADA",
    status_completed: "COMPLETADA",
    status_failed: "ERROR",
    move_down_tooltip: "Bajar prioridad",
    move_up_tooltip: "Subir prioridad",
    move_top_tooltip: "Mover al principio de la cola",

    pause_btn: "PAUSAR",
    retry_now_btn: "REINTENTAR AHORA",
    resume_btn: "REANUDAR",
    logs_word: "LOGS",
    hide_logs_word: "OCULTAR LOGS",
    open_folder_btn: "ABRIR CARPETA",
    remove_btn: "QUITAR",
    remove_only_btn: "SOLO QUITAR",
    remove_only_tooltip: "Quitar de la lista conservando el archivo en disco",
    delete_file_btn: "BORRAR ARCHIVO",
    delete_file_tooltip: "Quitar de la lista y eliminar el archivo del disco",
    cancel_btn: "CANCELAR",

    verbose_logs_title: "SALIDA VERBOSE DE WGET",
    copy_btn: "COPIAR",
    no_logs_yet: "(sin salida todavía)",

    confirm_title: "CONFIRMAR DESCARGA",
    total_size_label: "TAMAÑO TOTAL",
    unknown_size: "Desconocido",
    supports_resume: "SOPORTA REANUDACIÓN",
    resume_not_announced: "REANUDACIÓN NO ANUNCIADA",
    type_label: "Tipo",
    file_label: "ARCHIVO",
    file_placeholder: "Nombre de archivo",
    destination_label: "DESTINO",
    destination_placeholder: "Carpeta de destino",
    choose_btn: "ELEGIR",
    insert_top_label: "Agregar al principio de la cola (prioridad #1)",
    http_headers_label: "VER CABECERAS HTTP (WGET --SPIDER)",
    confirm_and_download_btn: "CONFIRMAR Y DESCARGAR",

    error_title: "ERROR AL VERIFICAR ENLACE",
    error_subtitle: "No se pudo verificar el archivo solicitado:",
    retry_btn: "REINTENTAR",
    close_btn: "CERRAR",
};

pub fn tr(lang: Language) -> &'static Strings {
    match lang {
        Language::En => &EN,
        Language::Es => &ES,
    }
}

pub fn format_waiting_retry(lang: Language, attempt: u32, rem_secs: u64) -> String {
    match lang {
        Language::En => format!("OFFLINE · RETRY #{attempt} IN {rem_secs}S"),
        Language::Es => format!("SIN RED · REINTENTO #{attempt} EN {rem_secs}S"),
    }
}
