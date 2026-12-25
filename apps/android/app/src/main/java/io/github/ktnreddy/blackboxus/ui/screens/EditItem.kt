package io.github.ktnreddy.blackboxus.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.ktnreddy.blackboxus.core.Api
import io.github.ktnreddy.blackboxus.core.FieldInput
import io.github.ktnreddy.blackboxus.core.ItemInput
import io.github.ktnreddy.blackboxus.core.ItemView
import io.github.ktnreddy.blackboxus.core.Rating
import io.github.ktnreddy.blackboxus.core.VaultSummary
import io.github.ktnreddy.blackboxus.core.errorMessage
import io.github.ktnreddy.blackboxus.ui.AppIcon
import io.github.ktnreddy.blackboxus.ui.AppIconView
import io.github.ktnreddy.blackboxus.ui.AreaField
import io.github.ktnreddy.blackboxus.ui.Chip
import io.github.ktnreddy.blackboxus.ui.ErrorText
import io.github.ktnreddy.blackboxus.ui.Field
import io.github.ktnreddy.blackboxus.ui.IconButton
import io.github.ktnreddy.blackboxus.ui.LetterBadge
import io.github.ktnreddy.blackboxus.ui.Palette
import io.github.ktnreddy.blackboxus.ui.Sheet
import io.github.ktnreddy.blackboxus.ui.StrengthMeter
import io.github.ktnreddy.blackboxus.ui.Switch
import io.github.ktnreddy.blackboxus.ui.Type
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** One row of the edit form. */
private data class Spec(
    val kind: String,
    val label: String,
    val concealed: Boolean = false,
    val multiline: Boolean = false,
    val placeholder: String? = null,
    val keyboard: KeyboardType = KeyboardType.Text,
    /** Hidden behind an "add" row until used. */
    val optional: Boolean = false,
    /**
     * The name a custom field is saved under (an address's "City"), so
     * autofill knows what it holds; empty for fields with a kind of their own.
     */
    val savedAs: String = "",
) {
    /** Where its value is kept in the form: by kind, or by kind and name. */
    val key: String
        get() = if (savedAs.isEmpty()) kind else "$kind:$savedAs"
}

/** An address row: a named text field, which address autofill reads. */
private fun address(name: String, keyboard: KeyboardType = KeyboardType.Text, optional: Boolean = false, placeholder: String? = null) =
    Spec("text", name, keyboard = keyboard, optional = optional, savedAs = name, placeholder = placeholder)

/** An identity document's number: hidden, and only there once added. */
private fun document(name: String) = Spec("concealed", name, concealed = true, optional = true, savedAs = name)

private val FORMS = mapOf(
    "login" to listOf(
        Spec("username", "Username or email", keyboard = KeyboardType.Email),
        Spec("password", "Password", concealed = true),
        Spec("url", "Website", placeholder = "example.com", keyboard = KeyboardType.Uri),
        Spec("totp", "One-time code secret", concealed = true, placeholder = "Setup key or otpauth:// link", optional = true),
        Spec("notes", "Notes", multiline = true, optional = true),
    ),
    "note" to listOf(Spec("notes", "Note", multiline = true)),
    "card" to listOf(
        Spec("cardholder", "Name on card"),
        Spec("card_number", "Card number", concealed = true, placeholder = "1234 5678 9012 3456", keyboard = KeyboardType.Number),
        Spec("card_expiry", "Expiry date", placeholder = "MM/YY", keyboard = KeyboardType.Number),
        Spec("card_code", "Security code", concealed = true, placeholder = "123", keyboard = KeyboardType.NumberPassword),
        Spec("notes", "Notes", multiline = true, optional = true),
    ),
    // Filled into delivery and contact forms. The names match the ones the
    // Rust side reads for autofill (crates/app-core/src/autofill.rs).
    "identity" to listOf(
        address("Full name"),
        address("Email", KeyboardType.Email, placeholder = "you@example.com"),
        address("Phone", KeyboardType.Phone),
        address("Address"),
        address("Address line 2", optional = true),
        address("City"),
        address("State or region"),
        address("Postal code"),
        address("Country"),
        // Concealed, and named as the imports name them.
        document("Passport number"),
        document("PAN number"),
        document("Licence number"),
        Spec("notes", "Notes", multiline = true, optional = true),
    ),
)

private val KINDS = listOf("login" to "Login", "card" to "Card", "identity" to "Address", "note" to "Secure note")
private val NAMES = mapOf("login" to "login", "card" to "card", "identity" to "address", "note" to "secure note")
private val HIDDEN_KINDS = setOf("concealed", "password", "card_number", "card_code", "totp")

/** A field the form has no row of its own for. */
private class Extra(kind: String, label: String, value: String) {
    var kind by mutableStateOf(kind)
    var label by mutableStateOf(label)
    var value by mutableStateOf(value)
    /** Just added: the keyboard opens on its name. */
    var fresh = false
    /** Saving was tried with a value but no name. */
    var unnamed by mutableStateOf(false)
    val nameFocus = FocusRequester()
}

/** Custom fields can be renamed and hidden; others keep their kind. */
private fun custom(kind: String) = kind == "text" || kind == "concealed"

/**
 * `EditItem.svelte`: a new item or changes to one. Concealed values are
 * fetched to fill the form and leave with it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditItem(
    vault: VaultSummary,
    vaults: List<VaultSummary>,
    /** The item being edited, or null for a new one. */
    existing: ItemView?,
    type: String,
    onClose: () -> Unit,
    onSaved: (id: String, vault: String) -> Unit,
    /** The form's values without fetching: a new password, previews, tests. */
    preview: Map<String, String>? = null,
    previewExtra: List<FieldInput> = emptyList(),
) {
    val scope = rememberCoroutineScope()
    val initial = if (type in FORMS) type else "login"
    var kind by remember { mutableStateOf(initial) }
    var target by remember { mutableStateOf(vault) }
    var title by remember { mutableStateOf(existing?.title ?: "") }
    var tagText by remember { mutableStateOf(existing?.tags?.joinToString(", ") ?: "") }
    var expires by remember { mutableStateOf(existing?.expires ?: "") }
    val values = remember { mutableStateMapOf<String, String>().apply { preview?.let { putAll(it) } } }
    val extra = remember {
        mutableStateListOf<Extra>().apply {
            previewExtra.forEach { f -> add(Extra(f.kind, f.label, f.value).apply { unnamed = label.isEmpty() && value.isNotEmpty() }) }
        }
    }
    val added = remember { mutableStateMapOf<String, Boolean>() }
    var busy by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(existing != null && preview == null) }
    var error by remember { mutableStateOf("") }
    var picking by remember { mutableStateOf(false) }
    var rating by remember { mutableStateOf<Rating?>(null) }
    /** Scanning a one-time code's QR code with the camera. */
    var scanning by remember { mutableStateOf(false) }
    val specs = FORMS.getValue(kind)

    if (existing != null && preview == null) {
        LaunchedEffect(existing.id) {
            try {
                val keys = FORMS.getValue(initial).map { it.key }.toSet()
                val filled = mutableMapOf<String, String>()
                existing.fields.forEachIndexed { i, f ->
                    val value = if (f.concealed) Api.revealField(vault.id, existing.id, i) else f.value ?: ""
                    // A named field fills its own row (an address's "City");
                    // other kinds fill theirs only when unnamed.
                    val key = if (custom(f.kind) && f.label.isNotEmpty()) "${f.kind}:${f.label}" else f.kind
                    if (key in keys && key !in filled && (custom(f.kind) || f.label.isEmpty())) filled[key] = value
                    else extra.add(Extra(f.kind, f.label, value))
                }
                values.putAll(filled)
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                loading = false
            }
        }
    }

    /** The website and the password last made to fit its rules. */
    var fitted by remember { mutableStateOf<Pair<String, String>?>(null) }

    // Rate the password as it's typed.
    val password = values["password"] ?: ""
    LaunchedEffect(password, kind) {
        if (kind != "login" || password.isEmpty()) {
            rating = null
            return@LaunchedEffect
        }
        delay(150)
        rating = runCatching { Api.ratePassword(password, "") }.getOrNull()
    }

    fun visible(s: Spec) = !s.optional || added[s.key] == true || (values[s.key] ?: "").isNotEmpty()
    val enabled = !busy && !loading

    fun save() {
        if (!enabled || title.isBlank()) return
        // A custom field with a value needs a name to be found by.
        extra.forEach { it.unnamed = custom(it.kind) && it.label.isBlank() && it.value.isNotEmpty() }
        extra.firstOrNull { it.unnamed }?.let {
            it.nameFocus.requestFocus()
            return
        }
        busy = true
        error = ""
        scope.launch {
            try {
                val fields = specs.map { FieldInput(it.kind, it.savedAs, values[it.key] ?: "") } +
                    extra.map { FieldInput(it.kind, it.label, it.value) }
                val input = ItemInput(
                    type = if (existing != null && existing.type !in FORMS) existing.type else kind,
                    title = title.trim(),
                    // A custom field left empty altogether is dropped.
                    fields = fields.filter { !custom(it.kind) || it.label.isNotBlank() || it.value.isNotEmpty() },
                    tags = tagText.split(",").map { it.trim() }.filter { it.isNotEmpty() },
                    expires = if (kind == "card") null else expires,
                )
                val id = Api.saveItem(target.id, existing?.id, input)
                values.clear()
                onSaved(id, target.id)
            } catch (e: Exception) {
                error = errorMessage(e)
            } finally {
                busy = false
            }
        }
    }

    Column(Modifier.fillMaxSize().background(Palette.bg).imePadding()) {
        Row(
            Modifier.fillMaxWidth().statusBarsPadding().padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(AppIcon.X, "Close", onClose, enabled = !busy)
            Text(
                "${if (existing != null) "Edit" else "New"} ${NAMES[kind]}",
                style = Type.body.copy(fontSize = 17.sp, fontWeight = FontWeight.Medium),
                modifier = Modifier.weight(1f).padding(horizontal = 8.dp), textAlign = androidx.compose.ui.text.style.TextAlign.Center,
            )
            val can = enabled && title.isNotBlank()
            Box(
                Modifier.heightIn(min = 44.dp).clip(CircleShape).background(if (can) Palette.accent else Palette.panel2)
                    .clickable(enabled = can, role = Role.Button) { save() }.padding(horizontal = 20.dp, vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (busy) "Saving…" else "Save",
                    style = Type.body.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = if (can) Palette.accentInk else Palette.dim),
                )
            }
        }

        if (existing == null) {
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                for ((id, name) in KINDS) Chip(name, kind == id, { kind = id })
            }
        }

        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // An address has a full name of its own, so its title is a label.
            Field(
                title, { title = it },
                label = if (kind == "identity") "Label" else "Name",
                placeholder = when (kind) {
                    "identity" -> "Home, Work…"
                    "login" -> "GitHub, Netflix…"
                    "card" -> "Travel card, Personal Visa…"
                    "note" -> "Wi-Fi password, Locker code…"
                    else -> null
                },
                enabled = enabled, capitalization = KeyboardCapitalization.Words,
            )

            for (s in specs.filter(::visible)) {
                val value = values[s.key] ?: ""
                val set: (String) -> Unit = { values[s.key] = it }
                when {
                    s.kind == "password" -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Field(value, set, label = "Password", password = true, enabled = enabled, trailing = {
                            IconButton(AppIcon.Refresh, "Make a new password", {
                                scope.launch {
                                    val url = values["url"].orEmpty()
                                    runCatching { Api.passwordFor(url) }
                                        .onSuccess {
                                            values["password"] = it.password
                                            fitted = if (it.fits_site) url to it.password else null
                                        }
                                        .onFailure { error = errorMessage(it) }
                                }
                            }, filled = true, enabled = enabled)
                        })
                        rating?.let { StrengthMeter(it.score, it.label) }
                        if (fitted == values["url"].orEmpty() to value) {
                            Text("Made to fit this website's own password rules.", style = Type.small, modifier = Modifier.padding(horizontal = 4.dp))
                        }
                    }
                    s.multiline -> AreaField(value, set, label = s.label, minLines = 4, mono = false)
                    else -> Field(
                        value, set, label = s.label, placeholder = s.placeholder, password = s.concealed,
                        keyboard = s.keyboard, enabled = enabled, mono = s.kind in setOf("card_number", "card_expiry", "card_code"),
                        trailing = if (s.kind == "totp") {
                            { IconButton(AppIcon.Scan, "Scan the QR code", { scanning = true }, tint = Palette.muted, enabled = enabled) }
                        } else {
                            null
                        },
                    )
                }
            }

            extra.forEachIndexed { j, x ->
                ExtraField(x, enabled, onRemove = { extra.removeAt(j) })
            }

            BoxCard {
                val adds = specs.filterNot(::visible)
                adds.forEach { s ->
                    AddRow(
                        when (s.kind) {
                            "totp" -> "Add one-time code"
                            "notes" -> "Add note"
                            else -> "Add ${s.label.lowercase()}"
                        },
                        if (s.kind == "totp") AppIcon.Clock else AppIcon.Plus,
                        hint = if (s.kind == "totp") "Scan QR" else null,
                    ) {
                        added[s.key] = true
                        if (s.kind == "totp") scanning = true
                    }
                    Hair()
                }
                AddRow("Add custom field", AppIcon.Plus, hint = "PIN, account number…", enabled = enabled) {
                    extra.add(Extra("text", "", "").apply { fresh = true })
                }
            }

            // A card has its own expiry date.
            if (kind != "card") {
                LabelledBox(
                    if (kind == "login") "Change the password by" else "Runs out on",
                    if (kind == "login") "Optional. Security reminds you 30 days before."
                    else "Optional, for a passport, a warranty or the like. Security reminds you two months before.",
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (expires.isEmpty()) "No date" else day(LocalDate.parse(expires).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()),
                            style = Type.body.copy(color = if (expires.isEmpty()) Palette.dim else Palette.text),
                            modifier = Modifier.weight(1f).clickable(enabled = enabled, role = Role.Button) { picking = true }.padding(vertical = 8.dp),
                        )
                        if (expires.isNotEmpty()) Pill("Clear", enabled = enabled) { expires = "" }
                        else Pill("Choose", enabled = enabled, color = Palette.accent) { picking = true }
                    }
                }
            }
            LabelledBox("Tags", "Tags group items like folders. They show as filters above your list.") {
                Box(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                    if (tagText.isEmpty()) Text("Work, Bank… separated by commas", style = Type.body.copy(color = Palette.dim))
                    BasicTextField(
                        tagText, { tagText = it }, enabled = enabled, singleLine = true,
                        textStyle = Type.body, cursorBrush = SolidColor(Palette.accent),
                        // The last field: Done saves, as on iPhone.
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words, imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { if (enabled && title.isNotBlank()) save() }),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            ErrorText(error)
        }

        // A hairline above, so the form clearly scrolls under the footer.
        Hair()
        Row(
            Modifier.fillMaxWidth().background(Palette.bg).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            AppIconView(AppIcon.Vault, size = 18.dp, tint = Palette.muted)
            Text("Saving to", style = Type.label)
            val choices = vaults.filter { it.writable }
            if (existing == null && choices.size > 1) {
                // A dropdown, as on iPhone, rather than a sheet.
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    Dropdown(
                        label = "Save to",
                        shown = target.name,
                        options = choices.map { it.id to it.name },
                        on = false,
                        onPick = { id -> choices.firstOrNull { it.id == id }?.let { target = it } },
                    )
                }
            } else {
                Text(target.name, style = Type.label.copy(color = Palette.text, fontWeight = FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            }
        }
    }

    if (scanning) {
        ScanOverlay(
            onScanned = {
                scanning = false
                values["totp"] = it.trim()
            },
            onClose = { why ->
                scanning = false
                if (why != null) error = why
            },
        )
    }

    if (picking) {
        val start = expires.takeIf { it.isNotEmpty() }?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: LocalDate.now().plusMonths(6)
        val state = rememberDatePickerState(initialSelectedDateMillis = start.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli())
        val colors = DatePickerDefaults.colors(
            containerColor = Palette.panel,
            selectedDayContainerColor = Palette.accent,
            selectedDayContentColor = Palette.accentInk,
            todayDateBorderColor = Palette.accent,
            todayContentColor = Palette.accentSoft,
        )
        DatePickerDialog(
            onDismissRequest = { picking = false },
            confirmButton = {
                TextButton({
                    state.selectedDateMillis?.let { ms -> expires = Instant.ofEpochMilli(ms).atZone(ZoneOffset.UTC).toLocalDate().toString() }
                    picking = false
                }) { Text("Set", style = Type.link) }
            },
            dismissButton = { TextButton({ picking = false }) { Text("Cancel", style = Type.link.copy(color = Palette.soft)) } },
            colors = colors,
        ) { DatePicker(state, colors = colors) }
    }
}

@Composable
private fun ExtraField(x: Extra, enabled: Boolean, onRemove: () -> Unit) {
    val valueFocus = remember { FocusRequester() }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (custom(x.kind)) {
                FieldName(x, enabled, Modifier.weight(1f), onNext = { valueFocus.requestFocus() })
                Text("Hidden", style = Type.label)
                Switch(x.kind == "concealed", { on -> x.kind = if (on) "concealed" else "text" }, enabled = enabled)
            } else {
                Text(x.label.ifEmpty { FIELD_LABELS[x.kind] ?: "Field" }, style = Type.label, modifier = Modifier.weight(1f).padding(start = 4.dp))
            }
            IconButton(AppIcon.X, "Remove ${x.label.ifEmpty { FIELD_LABELS[x.kind] ?: "field" }}", onRemove, tint = Palette.muted, enabled = enabled)
        }
        if (x.unnamed) Text("Give this field a name", style = Type.small.copy(color = Palette.danger), modifier = Modifier.padding(start = 4.dp))
        if (x.kind == "notes") {
            AreaField(x.value, { x.value = it }, minLines = 3, mono = false)
        } else {
            Field(x.value, { x.value = it }, Modifier.focusRequester(valueFocus), password = x.kind in HIDDEN_KINDS, enabled = enabled)
        }
    }
}

/** A custom field's name, written straight into its label. */
@Composable
private fun FieldName(x: Extra, enabled: Boolean, modifier: Modifier, onNext: () -> Unit) {
    if (x.fresh) {
        LaunchedEffect(Unit) {
            x.fresh = false
            x.nameFocus.requestFocus()
        }
    }
    Box(modifier.padding(start = 4.dp)) {
        if (x.label.isEmpty()) Text("Field name", style = Type.label.copy(color = Palette.dim))
        BasicTextField(
            x.label,
            {
                x.label = it
                if (it.isNotBlank()) x.unnamed = false
            },
            enabled = enabled, singleLine = true,
            textStyle = Type.label.copy(color = Palette.soft), cursorBrush = SolidColor(Palette.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Next),
            keyboardActions = KeyboardActions(onNext = { onNext() }),
            modifier = Modifier.fillMaxWidth().focusRequester(x.nameFocus).semantics { contentDescription = "Field name" },
        )
    }
}

@Composable
private fun AddRow(text: String, icon: AppIcon, hint: String? = null, enabled: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        AppIconView(icon, size = 20.dp, tint = Palette.accentSoft)
        Text(text, style = Type.body, modifier = Modifier.weight(1f))
        if (hint != null) Text(hint, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun LabelledBox(title: String, hint: String, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(Palette.panel).border(1.dp, Palette.line, shape).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(title, style = Type.label)
        content()
        Text(hint, style = Type.small)
    }
}
