import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Configuração pessoal (endereço do Deco etc.) vem do arquivo .env na raiz do monorepo
// ou de variáveis de ambiente — nunca do código. Veja .env.example.
val dotEnv = Properties().apply {
    val f = rootProject.file("../.env")
    if (f.exists()) f.reader().use { load(it) }
}
fun env(key: String, default: String = ""): String =
    System.getenv(key)?.takeIf { it.isNotBlank() } ?: dotEnv.getProperty(key)?.trim()?.trim('"') ?: default
fun quoted(s: String) = "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

android {
    namespace = "app.decomanager"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "app.decomanager"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"

        // Valores padrão das Configurações do app (dá pra mudar depois na própria tela)
        buildConfigField("String", "DECO_HOST", quoted(env("DECO_HOST")))
        buildConfigField("String", "DECO_SHARE", quoted(env("DECO_SHARE")))
        buildConfigField("int", "DECO_MAX_VIDEOS", env("DECO_MAX_VIDEOS", "5600").toIntOrNull()?.toString() ?: "5600")
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Assinado com a chave de debug: o APK é só para instalar no seu celular.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += setOf(
                "META-INF/DEPENDENCIES", "META-INF/LICENSE*", "META-INF/NOTICE*",
                "META-INF/*.md", "META-INF/versions/9/OSGI-INF/MANIFEST.MF",
            )
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core:1.7.8")
    implementation("androidx.core:core-ktx:1.19.1")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")

    // Cliente SMB (acesso ao HD do Deco)
    implementation("com.hierynomus:smbj:0.15.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517") // implementação real (o android.jar só tem stubs)
}

tasks.withType<Test>().configureEach {
    environment("DECO_IT", System.getenv("DECO_IT") ?: "")
    testLogging { events("passed", "failed", "skipped"); showStandardStreams = true }
}

// ./gradlew dist → compila o release e deixa o APK em ../dist/DecoDLNA.apk (pasta fora do git)
tasks.register<Copy>("dist") {
    group = "build"
    description = "Compila o release e copia o APK para dist/"
    dependsOn("assembleRelease")
    from(layout.buildDirectory.dir("outputs/apk/release"))
    include("*.apk")
    rename { "DecoDLNA.apk" }
    into(rootProject.layout.projectDirectory.dir("../dist"))
}
