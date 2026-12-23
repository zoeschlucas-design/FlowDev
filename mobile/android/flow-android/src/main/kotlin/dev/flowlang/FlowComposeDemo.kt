package dev.flowlang

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp

/**
 * Jetpack Compose demo screen running Flow source and FlowB bytecode on Android.
 */
@Composable
fun FlowPlaygroundScreen(modifier: Modifier = Modifier) {
    var source by remember {
        mutableStateOf(
            """
            Say "Hello from Flow on Android!"
            Set total to 6 times 7
            Say "Answer: " followed by total
            """.trimIndent()
        )
    }
    var output by remember { mutableStateOf("") }
    var bytecodeBytes by remember { mutableStateOf<Int?>(null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }

    Surface(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = "Flow Android Playground (v${FlowEngine.version()})",
                style = MaterialTheme.typography.titleLarge,
            )

            OutlinedTextField(
                value = source,
                onValueChange = { source = it },
                label = { Text("Flow Source") },
                modifier = Modifier.fillMaxWidth(),
                minLines = 6,
            )

            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Button(onClick = {
                    try {
                        FlowEngine().use { engine ->
                            output = engine.eval(source)
                            bytecodeBytes = null
                            errorMessage = null
                        }
                    } catch (e: FlowException) {
                        errorMessage = e.message ?: "Flow error (${e.code})"
                    }
                }) {
                    Text("Run Source")
                }

                OutlinedButton(onClick = {
                    try {
                        FlowEngine().use { engine ->
                            val image = engine.compile(source)
                            bytecodeBytes = image.size
                            output = engine.runBytecode(image)
                            errorMessage = null
                        }
                    } catch (e: FlowException) {
                        errorMessage = e.message ?: "Flow error (${e.code})"
                    }
                }) {
                    Text("Compile & Run FlowB")
                }
            }

            bytecodeBytes?.let { size ->
                Text(
                    text = "Compiled FlowB image: $size bytes",
                    style = MaterialTheme.typography.labelMedium,
                    fontFamily = FontFamily.Monospace,
                )
            }

            errorMessage?.let { err ->
                Card(
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.errorContainer,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = err,
                        color = MaterialTheme.colorScheme.onErrorContainer,
                        fontFamily = FontFamily.Monospace,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            Text(text = "Output", style = MaterialTheme.typography.titleMedium)

            Card(modifier = Modifier.fillMaxWidth()) {
                Text(
                    text = output.ifEmpty { "(no output yet)" },
                    fontFamily = FontFamily.Monospace,
                    modifier = Modifier.padding(12.dp),
                )
            }
        }
    }
}
