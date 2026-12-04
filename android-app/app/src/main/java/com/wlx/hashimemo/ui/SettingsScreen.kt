package com.wlx.hashimemo.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.wlx.hashimemo.sync.SyncConfig

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    onBack: () -> Unit,
    onSync: () -> Unit,
    syncing: Boolean,
    syncStatus: String,
) {
    val context = LocalContext.current
    val config = remember { SyncConfig(context) }
    var url by remember { mutableStateOf(config.url) }
    var user by remember { mutableStateOf(config.user) }
    var token by remember { mutableStateOf("") }
    var tokenSaved by remember { mutableStateOf(config.hasToken()) }
    var message by remember { mutableStateOf<String?>(null) }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text("Sincronização") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Voltar")
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                ),
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedTextField(
                value = url,
                onValueChange = { url = it },
                label = { Text("Servidor") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = user,
                onValueChange = { user = it },
                label = { Text("Usuário") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = token,
                onValueChange = { token = it },
                label = { Text(if (tokenSaved) "Token (salvo — deixe vazio para manter)" else "Token") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = {
                        config.url = url.trim()
                        config.user = user.trim()
                        if (token.isNotBlank()) {
                            runCatching { config.saveToken(token.trim()) }
                                .onSuccess {
                                    tokenSaved = true
                                    token = ""
                                    message = "Configuração salva; token no Keystore"
                                }
                                .onFailure { message = "Falha ao salvar token: ${it.message}" }
                        } else {
                            message = "Configuração salva"
                        }
                    },
                ) {
                    Text("Salvar")
                }
                TextButton(
                    onClick = {
                        config.clearToken()
                        tokenSaved = false
                        message = "Token removido"
                    },
                ) {
                    Text("Remover token")
                }
            }
            Text(
                text = if (tokenSaved) "Token guardado no Keystore" else "Sem token configurado",
                style = MaterialTheme.typography.bodySmall,
                color = if (tokenSaved) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
            )
            Button(
                onClick = onSync,
                enabled = tokenSaved && !syncing,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(if (syncing) "Sincronizando…" else "Sincronizar agora")
            }
            Text(
                text = syncStatus,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            message?.let {
                Text(
                    text = it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
    }
}
