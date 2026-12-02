package io.legado.app.model.analyzeRule

interface RuleDataInterface {

    val variableMap: HashMap<String, String>

    fun putVariable(key: String, value: String?)

    fun getVariable(key: String): String? {
        return variableMap[key]
    }

    fun get(key: String): String {
        return getVariable(key) ?: ""
    }

    fun put(key: String, value: String?): String {
        putVariable(key, value)
        return value ?: ""
    }

}