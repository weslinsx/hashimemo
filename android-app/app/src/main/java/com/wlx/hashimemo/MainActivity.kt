package com.wlx.hashimemo

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import com.wlx.hashimemo.data.NoteRepository
import com.wlx.hashimemo.sync.SyncScheduler
import com.wlx.hashimemo.ui.HashiMemoApp
import com.wlx.hashimemo.ui.theme.HashiMemoTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        SyncScheduler.schedule(applicationContext)
        val repository = NoteRepository(applicationContext)
        setContent {
            HashiMemoTheme {
                HashiMemoApp(repository)
            }
        }
    }
}
