plugins {
    `java-gradle-plugin`
    `maven-publish`
}

group = "java-formatter"
version = "0.1.0"

repositories {
    mavenCentral()
}

java {
    withSourcesJar()
}

tasks.withType<JavaCompile>().configureEach {
    options.release = 17
    options.compilerArgs.addAll(listOf("-Xlint:all", "-Werror"))
}

gradlePlugin {
    plugins {
        create("javaFormatter") {
            id = "java-formatter"
            displayName = "java-formatter"
            description = "Format Java sources, Gradle scripts and version catalogs with java-formatter"
            implementationClass = "javaformatter.gradle.JavaFormatterPlugin"
        }
    }
}

dependencies {
    testImplementation(platform("org.junit:junit-bom:6.1.3"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

val repositoryRoot = layout.projectDirectory.dir("..")
val executableOverride = providers.gradleProperty("javaFormatterExecutable")
val formatterExecutable = executableOverride.orElse(repositoryRoot.file("target/debug/java-formatter").asFile.absolutePath)

val cargoBuild = tasks.register<Exec>("cargoBuild") {
    description = "Builds the java-formatter binary the functional tests run"
    workingDir(repositoryRoot)
    commandLine("cargo", "build", "--bin", "java-formatter")
    onlyIf { !executableOverride.isPresent }
}

tasks.test {
    useJUnitPlatform()
    dependsOn(cargoBuild)
    inputs.file(formatterExecutable).withPropertyName("javaFormatterExecutable")
    systemProperty("javaFormatterExecutable", formatterExecutable.get())
}
