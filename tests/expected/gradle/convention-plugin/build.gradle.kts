plugins {
    `kotlin-dsl`
    `maven-publish`
}

group = "com.example.buildlogic"

java { toolchain.languageVersion.set(JavaLanguageVersion.of(17)) }

dependencies {
    compileOnly(libs.android.gradlePlugin)
    compileOnly(libs.kotlin.gradlePlugin)
    implementation(libs.spotless.gradlePlugin)
}

gradlePlugin {
    plugins {
        register("androidApplication") {
            id = "example.android.application"
            implementationClass = "AndroidApplicationConventionPlugin"
        }
        register("jvmLibrary") {
            id = "example.jvm.library"
            implementationClass = "JvmLibraryConventionPlugin"
        }
    }
}

val generateVersionFile by tasks.registering {
    val output = layout.buildDirectory.file("generated/version.txt")
    outputs.file(output)
    doLast {
        val text = """
            |version=${project.version}
            |   commit=${providers.exec { commandLine("git", "rev-parse", "HEAD") }.standardOutput.asText.get().trim()}
        """.trimMargin()
        output.get().asFile.writeText(text)
    }
}

tasks.named<Test>("test") {
    useJUnitPlatform()
    val isCi = providers.environmentVariable("CI").isPresent
    maxParallelForks = when {
        isCi -> 1
        else -> (Runtime.getRuntime().availableProcessors() / 2)
                .coerceAtLeast(1)
    }
    systemProperty("junit.jupiter.execution.parallel.enabled",
            isCi && project.hasProperty("parallel")
            || project.hasProperty("forceParallel"))
}

publishing {
    publications {
        create<MavenPublication>("maven") {
            from(components["java"])
            pom {
                name.set("Build logic")
                description.set(
                    "Convention plugins for " +
                            "the sample project"
                )
            }
        }
    }
}
