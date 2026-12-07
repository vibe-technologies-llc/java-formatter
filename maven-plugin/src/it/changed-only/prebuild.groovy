def git(String... arguments) {
    def command = ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"] + arguments.toList()
    def builder = new ProcessBuilder(command).directory(basedir).redirectErrorStream(true)

    builder.environment().put("GIT_CONFIG_GLOBAL", "/dev/null")
    builder.environment().put("GIT_CONFIG_NOSYSTEM", "1")

    def process = builder.start()
    def output = process.inputStream.getText("UTF-8")

    assert process.waitFor() == 0 : "git ${arguments.toList()} failed: ${output}"
}

git("init")
git("add", "-A")
git("commit", "-m", "initial")

def app = new File(basedir, "src/main/java/demo/App.java")

app.setText(app.getText("UTF-8").replace("int x=1", "int x=2"), "UTF-8")
